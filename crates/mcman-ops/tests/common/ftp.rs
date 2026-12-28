use std::{
    fmt::Debug,
    io::Cursor,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};

use async_trait::async_trait;
use libunftp::{
    auth::{AuthenticationError, Authenticator, Credentials, DefaultUser},
    storage::{Fileinfo, Result as Stored, StorageBackend},
    ServerBuilder,
};
use mcman_ops::{
    project::{build, Project, TargetSelection},
    publish::Server,
    resolve::LockfileReuse,
};
use mcman_output::TaskReporter;
use tempfile::TempDir;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::Notify,
};
use unftp_sbe_fs::{Filesystem, Meta};

use super::ScratchProject;

pub const PASSWORD: &str = "hunter2";

#[derive(Clone, Copy, Debug)]
pub struct Sabotage {
    pub file: &'static str,
    pub kept: usize,
    pub then_hang_up: bool,
}

#[derive(Clone)]
pub struct Certificate {
    pub certificate: PathBuf,
    pub key: PathBuf,
}

pub struct FtpServer {
    files: TempDir,
    port: u16,
    sabotage: Arc<Mutex<Option<Sabotage>>>,
}

impl FtpServer {
    pub fn start(tls: Option<Certificate>) -> Self {
        let files = TempDir::new().expect("a temp dir");
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("a port").port();
        let sabotage = Arc::<Mutex<Option<Sabotage>>>::default();
        let root = files.path().to_owned();
        let shared = sabotage.clone();
        thread::spawn(move || {
            for connection in listener.incoming() {
                let connection = connection.expect("a connection");
                let (root, sabotage, tls) = (root.clone(), shared.clone(), tls.clone());
                thread::spawn(move || serve(connection, root, sabotage, tls));
            }
        });

        Self {
            files,
            port,
            sabotage,
        }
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
        *self.sabotage.lock().expect("unpoisoned") = sabotage;
    }
}

fn serve(
    connection: TcpStream,
    root: PathBuf,
    sabotage: Arc<Mutex<Option<Sabotage>>>,
    tls: Option<Certificate>,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let hang_up = Arc::new(Notify::new());

    runtime.block_on(async {
        connection.set_nonblocking(true).expect("a socket");
        let connection = tokio::net::TcpStream::from_std(connection).expect("a socket");
        let storage = {
            let hang_up = hang_up.clone();
            move || Sabotaged {
                inner: Filesystem::new(root.clone()).expect("the folder"),
                sabotage: sabotage.clone(),
                hang_up: hang_up.clone(),
            }
        };
        let mut builder = ServerBuilder::with_authenticator(Box::new(storage), Arc::new(OneUser));
        if let Some(tls) = tls {
            builder = builder
                .ftps(tls.certificate, tls.key)
                .ftps_required(true, true);
        }
        let server = builder.build().expect("an FTP server");

        tokio::select! {
            _ = server.service(connection) => {}
            () = hang_up.notified() => {}
        }
    });
}

#[derive(Debug)]
struct OneUser;

#[async_trait]
impl Authenticator<DefaultUser> for OneUser {
    async fn authenticate(
        &self,
        username: &str,
        credentials: &Credentials,
    ) -> Result<DefaultUser, AuthenticationError> {
        match username == "me" && credentials.password.as_deref() == Some(PASSWORD) {
            true => Ok(DefaultUser),
            false => Err(AuthenticationError::BadPassword),
        }
    }
}

#[derive(Debug)]
struct Sabotaged {
    inner: Filesystem,
    sabotage: Arc<Mutex<Option<Sabotage>>>,
    hang_up: Arc<Notify>,
}

#[async_trait]
impl StorageBackend<DefaultUser> for Sabotaged {
    type Metadata = Meta;

    async fn metadata<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &DefaultUser,
        path: P,
    ) -> Stored<Meta> {
        self.inner.metadata(user, path).await
    }

    async fn list<P: AsRef<Path> + Send + Debug>(
        &self,
        user: &DefaultUser,
        path: P,
    ) -> Stored<Vec<Fileinfo<PathBuf, Meta>>> {
        self.inner.list(user, path).await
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
        let sabotage = self
            .sabotage
            .lock()
            .expect("unpoisoned")
            .filter(|sabotage| path.as_ref().ends_with(sabotage.file));
        let Some(sabotage) = sabotage else {
            return self.inner.put(user, input, path, start).await;
        };

        let mut sent = Vec::new();
        input.read_to_end(&mut sent).await?;
        sent.truncate(sabotage.kept);
        let stored = self.inner.put(user, Cursor::new(sent), path, start).await?;
        if sabotage.then_hang_up {
            self.hang_up.notify_one();
            std::future::pending::<()>().await;
        }

        Ok(stored)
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
        self.inner.rename(user, from, to).await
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

pub async fn publish(
    project: &ScratchProject,
    address: &str,
    password: &str,
) -> miette::Result<Published> {
    let loaded = Project::load(project.path("mcman.kdl")).await?;
    let context = project.context().await;
    let built = build(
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
    let server = Server::connect(address.parse()?, Some(&ask_password)).await?;
    let upload = server
        .compare(&context, built, &TaskReporter::silent())
        .await?;

    let paths = |files: &[mcman_ops::package_cache::ObjectFile]| {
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
    match published.up_to_date {
        true => upload.close().await,
        false => upload.run(&context, &TaskReporter::silent()).await?,
    }

    Ok(published)
}
