use std::{
    fmt::Debug,
    io::Cursor,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use async_trait::async_trait;
use libunftp::{
    auth::{AuthenticationError, Authenticator, Credentials, DefaultUser},
    storage::{ErrorKind, Fileinfo, Result as Stored, StorageBackend},
    ServerBuilder,
};
use mcman_ops::project::targets;
use mcman_output::TaskReporter;
use mcman_publish::{
    destination::ServerDestination,
    upload::{RemoteServer, Upload},
};
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, selection::TargetSelection,
};
use tempfile::TempDir;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::Notify,
};
use unftp_sbe_fs::{Filesystem, Meta};

use mcman_test_support::scratch_project::ScratchProject;

pub const PASSWORD: &str = "hunter2";

#[derive(Clone, Copy, Debug)]
pub enum Sabotage {
    CutShort {
        file: &'static str,
        kept: usize,
        then_hang_up: bool,
    },
    RefuseSize {
        file: &'static str,
    },
    RefuseListing {
        folder: &'static str,
    },
    RefuseRenameOntoAFile,
    HangUpOnRename {
        file: &'static str,
    },
}

#[derive(Clone)]
pub struct Certificate {
    pub certificate: PathBuf,
    pub key: PathBuf,
}

pub struct FtpServer {
    files: TempDir,
    port: u16,
    connections: Connections,
}

#[derive(Clone, Default)]
struct Connections {
    sabotage: Arc<Mutex<Option<Sabotage>>>,
    hang_up: Arc<Notify>,
    open: Arc<AtomicUsize>,
    logins: Arc<AtomicUsize>,
}

impl FtpServer {
    pub fn start(tls: Option<Certificate>) -> Self {
        let files = TempDir::new().expect("a temp dir");
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("a port").port();
        let connections = Connections::default();
        let root = files.path().to_owned();
        let shared = connections.clone();
        thread::spawn(move || {
            for connection in listener.incoming() {
                let connection = connection.expect("a connection");
                let (root, connections, tls) = (root.clone(), shared.clone(), tls.clone());
                connections.open.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || {
                    serve(connection, root, &connections, tls);
                    connections.open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });

        Self {
            files,
            port,
            connections,
        }
    }

    pub fn hang_up(&self) {
        self.connections.hang_up.notify_waiters();
        while self.connections.open.load(Ordering::SeqCst) > 0 {
            thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn logins(&self) -> usize {
        self.connections.logins.load(Ordering::SeqCst)
    }

    pub fn address(&self, scheme: &str) -> String {
        format!("{scheme}://me@127.0.0.1:{}/mc", self.port)
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.files.path().join(relative)
    }

    pub fn write(&self, relative: &str, contents: &str) {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
        std::fs::write(path, contents).expect("writes the file");
    }

    pub fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.path(relative)).expect("reads the file")
    }

    pub fn sabotage(&self, sabotage: Option<Sabotage>) {
        *self.connections.sabotage.lock().expect("unpoisoned") = sabotage;
    }
}

fn serve(
    connection: TcpStream,
    root: PathBuf,
    connections: &Connections,
    tls: Option<Certificate>,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");

    runtime.block_on(async {
        connection.set_nonblocking(true).expect("a socket");
        let connection = tokio::net::TcpStream::from_std(connection).expect("a socket");
        let storage = {
            let connections = connections.clone();
            move || Sabotaged {
                inner: Filesystem::new(root.clone()).expect("the folder"),
                connections: connections.clone(),
            }
        };
        let user = OneUser {
            logins: connections.logins.clone(),
        };
        let mut builder = ServerBuilder::with_authenticator(Box::new(storage), Arc::new(user));
        if let Some(tls) = tls {
            builder = builder
                .ftps(tls.certificate, tls.key)
                .ftps_required(true, true);
        }
        let server = builder.build().expect("an FTP server");

        tokio::select! {
            _ = server.service(connection) => {}
            () = connections.hang_up.notified() => {}
        }
    });
}

#[derive(Debug)]
struct OneUser {
    logins: Arc<AtomicUsize>,
}

#[async_trait]
impl Authenticator<DefaultUser> for OneUser {
    async fn authenticate(
        &self,
        username: &str,
        credentials: &Credentials,
    ) -> Result<DefaultUser, AuthenticationError> {
        self.logins.fetch_add(1, Ordering::SeqCst);
        if username == "me" && credentials.password.as_deref() == Some(PASSWORD) {
            Ok(DefaultUser)
        } else {
            Err(AuthenticationError::BadPassword)
        }
    }
}

#[derive(Debug)]
struct Sabotaged {
    inner: Filesystem,
    connections: Connections,
}

impl std::fmt::Debug for Connections {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Connections")
    }
}

impl Sabotaged {
    fn sabotage(&self) -> Option<Sabotage> {
        *self.connections.sabotage.lock().expect("unpoisoned")
    }

    async fn hang_up<T>(&self) -> T {
        self.connections.hang_up.notify_waiters();
        std::future::pending().await
    }
}

#[async_trait]
impl StorageBackend<DefaultUser> for Sabotaged {
    type Metadata = Meta;

    async fn metadata<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &DefaultUser,
        path: P,
    ) -> Stored<Meta> {
        match self.sabotage() {
            Some(Sabotage::RefuseSize { file }) if path.as_ref().ends_with(file) => {
                Err(ErrorKind::PermanentFileNotAvailable.into())
            }
            _ => self.inner.metadata(user, path).await,
        }
    }

    async fn list<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &DefaultUser,
        path: P,
    ) -> Stored<Vec<Fileinfo<PathBuf, Meta>>> {
        match self.sabotage() {
            Some(Sabotage::RefuseListing { folder }) if path.as_ref().ends_with(folder) => {
                Err(ErrorKind::PermanentDirectoryNotAvailable.into())
            }
            _ => self.inner.list(user, path).await,
        }
    }

    async fn get<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &DefaultUser,
        path: P,
        start: u64,
    ) -> Stored<Box<dyn AsyncRead + Send + Sync + Unpin>> {
        self.inner.get(user, path, start).await
    }

    async fn put<P: AsRef<Path> + Send + Debug, R: AsyncRead + Send + Sync + Unpin + 'static>(
        &self,
        user: &DefaultUser,
        mut input: R,
        path: P,
        start: u64,
    ) -> Stored<u64> {
        match self.sabotage() {
            Some(Sabotage::CutShort {
                file,
                kept,
                then_hang_up,
            }) if path.as_ref().ends_with(file) => {
                let mut sent = Vec::new();
                input.read_to_end(&mut sent).await?;
                sent.truncate(kept);
                let stored = self.inner.put(user, Cursor::new(sent), path, start).await?;
                if then_hang_up {
                    self.hang_up::<()>().await;
                }

                Ok(stored)
            }
            _ => self.inner.put(user, input, path, start).await,
        }
    }

    async fn del<P: AsRef<Path> + Send + Debug>(&self, user: &DefaultUser, path: P) -> Stored<()> {
        self.inner.del(user, path).await
    }

    async fn mkd<P: AsRef<Path> + Send + Debug>(&self, user: &DefaultUser, path: P) -> Stored<()> {
        self.inner.mkd(user, path).await
    }

    async fn rename<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &DefaultUser,
        from: P,
        to: P,
    ) -> Stored<()> {
        match self.sabotage() {
            Some(Sabotage::RefuseRenameOntoAFile)
                if self.inner.metadata(user, to.as_ref()).await.is_ok() =>
            {
                Err(ErrorKind::PermanentFileNotAvailable.into())
            }
            Some(Sabotage::HangUpOnRename { file }) if to.as_ref().ends_with(file) => {
                self.hang_up().await
            }
            _ => self.inner.rename(user, from, to).await,
        }
    }

    async fn rmd<P: AsRef<Path> + Send + Debug>(&self, user: &DefaultUser, path: P) -> Stored<()> {
        self.inner.rmd(user, path).await
    }

    async fn cwd<P: AsRef<Path> + Send + Debug>(&self, user: &DefaultUser, path: P) -> Stored<()> {
        self.inner.cwd(user, path).await
    }
}

pub fn with_causes(error: &miette::Report) -> String {
    let messages: Vec<String> = error.chain().map(ToString::to_string).collect();

    messages.join(": ")
}

#[derive(Debug)]
pub struct Published {
    pub unencrypted: bool,
    pub up_to_date: bool,
    pub new: Vec<String>,
    pub changed_there: Vec<String>,
    pub left_alone: Vec<String>,
    pub removed: Vec<String>,
}

pub async fn compared(
    project: &ScratchProject,
    destination: ServerDestination,
    password: &str,
) -> miette::Result<(AppContext, Upload)> {
    let loaded = Project::load(project.path("mcman.kdl")).await?;
    let context = project.context().await;
    let built = targets::build(
        &context,
        &loaded,
        &TargetSelection::All,
        &LockfileReuse::Prefer,
        &TaskReporter::silent(),
    )
    .await?
    .pop()
    .expect("one target");
    let password = password.to_owned();
    let ask_password = move |_: &str| Ok(password.clone());
    let server =
        RemoteServer::connect(destination, &context.credentials, Some(&ask_password)).await?;
    let upload = server
        .compare(&context, built, &TaskReporter::silent())
        .await?;

    Ok((context, upload))
}

pub async fn publish(
    project: &ScratchProject,
    address: &str,
    password: &str,
) -> miette::Result<Published> {
    publish_to(project, address.parse()?, password).await
}

pub async fn publish_to(
    project: &ScratchProject,
    destination: ServerDestination,
    password: &str,
) -> miette::Result<Published> {
    let (context, upload) = compared(project, destination, password).await?;

    let paths = |files: &[mcman_resolve::package_cache::object_file::ObjectFile]| {
        files.iter().map(|file| file.path.to_string()).collect()
    };
    let published = Published {
        unencrypted: upload.is_unencrypted(),
        up_to_date: upload.is_up_to_date()?,
        new: paths(&upload.new),
        changed_there: paths(&upload.changed_there),
        left_alone: upload.left_alone.iter().map(ToString::to_string).collect(),
        removed: upload.removed.iter().map(ToString::to_string).collect(),
    };
    if published.up_to_date {
        upload.close().await;
    } else {
        upload.run(&context, &TaskReporter::silent()).await?;
    }

    Ok(published)
}
