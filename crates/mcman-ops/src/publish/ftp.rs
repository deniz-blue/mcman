use std::{collections::HashSet, sync::Arc};

use async_trait::async_trait;
use jiff::tz::TimeZone;
use mcman_io::relative_path::RelativePath;
use miette::{bail, miette, IntoDiagnostic, Result, WrapErr};
use rustls_platform_verifier::BuilderVerifierExt;
use suppaftp::{
    tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream},
    tokio_rustls::{
        rustls::{crypto::ring, ClientConfig},
        TlsConnector,
    },
    types::FileType,
    FtpError, FtpResult, Mode, Status,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::Mutex,
};

use crate::publish::{
    destination::FtpDestination,
    remote::{folders_above, path_in, RemoteEntry, RemoteFolder, READ_AT_ONCE, UNFINISHED},
    upload::PasswordPrompt,
};

pub(crate) struct FtpFolder {
    session: Mutex<Session>,
    folder: String,
    encrypted: bool,
}

struct Session {
    stream: AsyncRustlsFtpStream,
    made_folders: HashSet<String>,
}

impl FtpFolder {
    pub async fn connect(
        destination: &FtpDestination,
        ask_password: Option<&PasswordPrompt>,
    ) -> Result<Self> {
        let FtpDestination { user, host, .. } = destination;
        let Some(ask_password) = ask_password else {
            bail!("FTP needs the password typed at a terminal, and there is none");
        };
        let (mut stream, encrypted) = open(destination).await?;
        let question = match encrypted {
            true => format!("Password for {user} on {host}"),
            false => format!("Password for {user} on {host}, sent unencrypted"),
        };
        let password = ask_password(&question)?;
        stream.login(user, &password).await.map_err(|error| {
            // A server may repeat what it was sent, the password included, in its reply.
            match error {
                FtpError::UnexpectedResponse(_) => {
                    miette!("`{host}` refused the login for {user}")
                }
                error => miette!("could not log in to `{host}`: {error}"),
            }
        })?;
        stream
            .transfer_type(FileType::Binary)
            .await
            .into_diagnostic()?;
        stream.set_passive_nat_workaround(true);
        if stream
            .get_ref()
            .await
            .peer_addr()
            .into_diagnostic()?
            .is_ipv6()
        {
            stream.set_mode(Mode::ExtendedPassive);
        }
        if stream
            .feat()
            .await
            .is_ok_and(|features| features.contains_key("UTF8"))
        {
            let _ = stream.opts("UTF8", Some("ON")).await;
        }

        Ok(Self {
            session: Mutex::new(Session {
                stream,
                made_folders: HashSet::new(),
            }),
            folder: destination.folder.clone(),
            encrypted,
        })
    }
}

async fn open(destination: &FtpDestination) -> Result<(AsyncRustlsFtpStream, bool)> {
    let host = destination.host.as_str();
    let address = (host, destination.port.unwrap_or(21));
    let plain = || async {
        AsyncRustlsFtpStream::connect(address)
            .await
            .into_diagnostic()
            .wrap_err_with(|| format!("could not connect to `{host}`"))
    };
    let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()
        .into_diagnostic()?
        .with_platform_verifier()
        .into_diagnostic()?
        .with_no_client_auth();
    let connector = AsyncRustlsConnector::from(TlsConnector::from(Arc::new(config)));

    match plain().await?.into_secure(connector, host).await {
        Ok(secured) => Ok((secured, true)),
        Err(FtpError::UnexpectedResponse(_)) if !destination.requires_tls => {
            Ok((plain().await?, false))
        }
        Err(FtpError::UnexpectedResponse(_)) => {
            Err(miette!("`{host}` offers no TLS, which `ftps://` asks for"))
        }
        Err(error) => Err(error)
            .into_diagnostic()
            .wrap_err_with(|| format!("could not start TLS with `{host}`")),
    }
}

impl Session {
    async fn make_folders(&mut self, full: &str) {
        for folder in folders_above(full) {
            if self.made_folders.insert(folder.to_owned()) {
                // MKD answers 550 both for a folder that exists and for one it may not make.
                let _ = self.stream.mkdir(folder).await;
            }
        }
    }

    async fn size_of(&mut self, full: &str) -> FtpResult<Option<u64>> {
        match self.stream.size(full).await {
            Ok(size) => Ok(Some(size as u64)),
            Err(FtpError::UnexpectedResponse(response))
                if response.status == Status::FileUnavailable =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    async fn upload(
        &mut self,
        full: &str,
        contents: &mut (dyn AsyncRead + Unpin + Send),
        executable: bool,
    ) -> Result<()> {
        self.make_folders(full).await;
        let unfinished = format!("{full}{UNFINISHED}");
        let mut upload = self
            .stream
            .put_with_stream(&unfinished)
            .await
            .into_diagnostic()?;
        let sent = tokio::io::copy(contents, &mut upload)
            .await
            .into_diagnostic()?;
        upload.finish().await.into_diagnostic()?;

        // An FTP server takes a data connection that drops early for the end of the file.
        let arrived = self.size_of(&unfinished).await.into_diagnostic()?;
        if arrived != Some(sent) {
            bail!(
                "the server has {} of the {sent} bytes sent",
                arrived.unwrap_or_default()
            );
        }
        if executable {
            let _ = self.stream.site(format!("CHMOD 755 {unfinished}")).await;
        }
        self.replace(&unfinished, full).await.into_diagnostic()
    }

    async fn replace(&mut self, from: &str, to: &str) -> FtpResult<()> {
        if let Err(refused) = self.stream.rename(from, to).await {
            // Some FTP servers refuse to rename onto a file that exists.
            if self.stream.rm(to).await.is_err() {
                return Err(refused);
            }
            self.stream.rename(from, to).await?;
        }

        Ok(())
    }
}

#[async_trait]
impl RemoteFolder for FtpFolder {
    fn transfers_at_once(&self) -> usize {
        1
    }

    fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    async fn entry(&self, path: &RelativePath) -> Result<Option<RemoteEntry>> {
        let full = path_in(&self.folder, path);
        let could_not = || format!("could not look at `{path}` on the server");
        let mut session = self.session.lock().await;
        let Some(length) = session
            .size_of(&full)
            .await
            .into_diagnostic()
            .wrap_err_with(could_not)?
        else {
            return Ok(None);
        };
        let written = session
            .stream
            .mdtm(&full)
            .await
            .into_diagnostic()
            .wrap_err_with(could_not)?;
        let modified = TimeZone::UTC
            .to_timestamp(written)
            .into_diagnostic()?
            .as_second();

        Ok(Some(RemoteEntry {
            is_file: true,
            length,
            modified,
            // SIZE and MDTM say nothing about permissions.
            executable: true,
        }))
    }

    async fn read(
        &self,
        path: &RelativePath,
        chunk: &mut (dyn for<'a> FnMut(&'a [u8]) + Send),
    ) -> Result<()> {
        let full = path_in(&self.folder, path);
        let could_not = || format!("could not read `{path}` on the server");
        let mut session = self.session.lock().await;
        let mut download = session
            .stream
            .retr_as_stream(&full)
            .await
            .into_diagnostic()
            .wrap_err_with(could_not)?;
        let mut buffer = vec![0; READ_AT_ONCE];

        loop {
            let read = download
                .read(&mut buffer)
                .await
                .into_diagnostic()
                .wrap_err_with(could_not)?;
            if read == 0 {
                return download
                    .finish()
                    .await
                    .into_diagnostic()
                    .wrap_err_with(could_not);
            }
            chunk(&buffer[..read]);
        }
    }

    async fn write(
        &self,
        path: &RelativePath,
        contents: &mut (dyn AsyncRead + Unpin + Send),
        executable: bool,
    ) -> Result<()> {
        let full = path_in(&self.folder, path);

        self.session
            .lock()
            .await
            .upload(&full, contents, executable)
            .await
            .wrap_err_with(|| format!("could not upload `{path}`"))
    }

    async fn discard_unfinished_write(&self, path: &RelativePath) -> Result<()> {
        let unfinished = format!("{}{UNFINISHED}", path_in(&self.folder, path));
        let mut session = self.session.lock().await;
        if session
            .size_of(&unfinished)
            .await
            .into_diagnostic()?
            .is_some()
        {
            session.stream.rm(&unfinished).await.into_diagnostic()?;
        }

        Ok(())
    }

    async fn remove_file(&self, path: &RelativePath) -> Result<()> {
        self.session
            .lock()
            .await
            .stream
            .rm(path_in(&self.folder, path))
            .await
            .into_diagnostic()
            .wrap_err_with(|| format!("could not remove `{path}` from the server"))
    }

    async fn remove_folder_if_empty(&self, path: &RelativePath) -> bool {
        self.session
            .lock()
            .await
            .stream
            .rmdir(path_in(&self.folder, path))
            .await
            .is_ok()
    }

    async fn close(self: Box<Self>) {
        let _ = self.session.into_inner().stream.quit().await;
    }
}
