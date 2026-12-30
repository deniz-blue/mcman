use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use async_trait::async_trait;
use jiff::tz::TimeZone;
use mcman_io::relative_path::RelativePath;
use miette::{bail, miette, IntoDiagnostic, Result, WrapErr};
use suppaftp::{
    tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream},
    tokio_rustls::{rustls::ClientConfig, TlsConnector},
    types::FileType,
    FtpError, FtpResult, Mode, Status,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::Mutex,
};

use crate::{
    certificate::CertificateCheck,
    destination::FtpDestination,
    remote::{folders_above, path_in, RemoteEntry, RemoteFolder, READ_AT_ONCE, UNFINISHED},
    upload::PasswordPrompt,
};

pub(crate) struct FtpFolder {
    session: Mutex<FtpSession>,
    folder: String,
    encrypted: bool,
}

struct FtpSession {
    stream: AsyncRustlsFtpStream,
    made_folders: HashSet<String>,
    listings: HashMap<String, Option<HashSet<String>>>,
}

pub enum Password<'a> {
    Set(&'a str),
    Asked(&'a PasswordPrompt),
}

impl FtpFolder {
    pub async fn connect(
        destination: &FtpDestination,
        password: Option<&str>,
        ask_password: Option<&PasswordPrompt>,
    ) -> Result<Self> {
        let FtpDestination { user, host, .. } = destination;
        let password = match (password, ask_password) {
            (Some(password), _) => Password::Set(password),
            (None, Some(ask)) => Password::Asked(ask),
            (None, None) => return Err(miette!(
                "FTP needs a password: set `FTP_PASSWORD`, or run this in a terminal to be asked for it"
            )),
        };
        let (mut stream, encrypted) = open(destination).await?;
        let (password, taken_from) = match password {
            Password::Set(password) => (
                password.to_owned(),
                " with the password from `FTP_PASSWORD` or the config file",
            ),
            Password::Asked(ask) => {
                let question = if encrypted {
                    format!("Password for {user} on {host}")
                } else {
                    format!("Password for {user} on {host}, sent unencrypted")
                };
                (ask(&question)?, "")
            }
        };
        stream.login(user, &password).await.map_err(|error| {
            // A server may repeat what it was sent, the password included, in its reply.
            match error {
                FtpError::UnexpectedResponse(_) => {
                    miette!("`{host}` refused the login for {user}{taken_from}")
                }
                error => miette!("could not log in to `{host}`: {error}"),
            }
        })?;
        prepare(&mut stream).await?;

        Ok(Self {
            session: Mutex::new(FtpSession {
                stream,
                made_folders: HashSet::new(),
                listings: HashMap::new(),
            }),
            folder: destination.folder.clone(),
            encrypted,
        })
    }
}

async fn prepare(stream: &mut AsyncRustlsFtpStream) -> Result<()> {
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

    Ok(())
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
    let pinned = destination.pinned_certificate.as_ref();
    let check = Arc::new(CertificateCheck::new(pinned)?);
    let config = ClientConfig::builder_with_provider(check.provider.clone())
        .with_safe_default_protocol_versions()
        .into_diagnostic()?
        .dangerous()
        .with_custom_certificate_verifier(check.clone())
        .with_no_client_auth();
    let connector = AsyncRustlsConnector::from(TlsConnector::from(Arc::new(config)));

    match plain().await?.into_secure(connector, host).await {
        Ok(secured) => Ok((secured, true)),
        Err(FtpError::UnexpectedResponse(_)) if !destination.requires_tls && pinned.is_none() => {
            Ok((plain().await?, false))
        }
        Err(FtpError::UnexpectedResponse(_)) => {
            let asked_by = match pinned {
                Some(_) => "a pinned certificate",
                None => "`ftps://`",
            };
            Err(miette!("`{host}` offers no TLS, which {asked_by} asks for"))
        }
        Err(error) => match check.refused.get() {
            Some(refused) => Err(refused.clone().into()),
            None => Err(error)
                .into_diagnostic()
                .wrap_err_with(|| format!("could not start TLS with `{host}`")),
        },
    }
}

impl FtpSession {
    fn stream_forgetting_listings(&mut self) -> &mut AsyncRustlsFtpStream {
        self.listings.clear();

        &mut self.stream
    }

    async fn make_folders(&mut self, full: &str) {
        for folder in folders_above(full) {
            if self.made_folders.insert(folder.to_owned()) {
                // MKD answers 550 both for a folder that exists and for one it may not make.
                self.listings.clear();
                let _ = self.stream.mkdir(folder).await;
            }
        }
    }

    async fn size_of(&mut self, full: &str) -> Result<Option<u64>> {
        match self.stream.size(full).await {
            Ok(size) => Ok(Some(size as u64)),
            Err(FtpError::UnexpectedResponse(response))
                if response.status == Status::FileUnavailable =>
            {
                // Servers also answer 550 when SIZE is not allowed or a file cannot be read.
                if self.is_listed(full).await? {
                    bail!("the server has `{full}` but gives no size for it: it may be a folder, or a file mcman is not allowed to read");
                }
                Ok(None)
            }
            Err(error) => Err(error).into_diagnostic(),
        }
    }

    async fn is_listed(&mut self, full: &str) -> Result<bool> {
        let mut sought = full;
        while let Some((folder, name)) = parent_and_name(sought) {
            if let Some(names) = self.names_in(folder).await.into_diagnostic()? {
                if sought == full {
                    return Ok(names.contains(name));
                }
                if !names.contains(name) {
                    return Ok(false);
                }
                break;
            }
            sought = folder;
        }
        let unlisted = match sought {
            "" => "the folder the login starts in".to_owned(),
            folder => format!("`{folder}`"),
        };
        Err(miette!(
            "the server will not list {unlisted}, so mcman cannot tell whether `{full}` is there"
        ))
    }

    async fn names_in(&mut self, folder: &str) -> FtpResult<Option<&HashSet<String>>> {
        if !self.listings.contains_key(folder) {
            let mut names = self.listed(folder).await?;
            if let Some(names) = &mut names {
                // vsftpd leaves out names that start with a dot unless it is given -a.
                let with_dots = self.listed(format!("-a {folder}").trim_end()).await?;
                names.extend(with_dots.into_iter().flatten());
            }
            self.listings.insert(folder.to_owned(), names);
        }

        Ok(self.listings[folder].as_ref())
    }

    async fn listed(&mut self, argument: &str) -> FtpResult<Option<HashSet<String>>> {
        let argument = Some(argument).filter(|argument| !argument.is_empty());
        match self.stream.nlst(argument).await {
            // Some servers answer NLST with whole paths rather than names.
            Ok(lines) => Ok(Some(
                lines
                    .iter()
                    .map(|line| line.rsplit('/').next().unwrap_or(line).to_owned())
                    .collect(),
            )),
            Err(FtpError::UnexpectedResponse(_)) => Ok(None),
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
            .stream_forgetting_listings()
            .put_with_stream(&unfinished)
            .await
            .into_diagnostic()?;
        let sent = tokio::io::copy(contents, &mut upload)
            .await
            .into_diagnostic()?;
        upload.finish().await.into_diagnostic()?;

        // An FTP server takes a data connection that drops early for the end of the file.
        let arrived = self.size_of(&unfinished).await?;
        if arrived != Some(sent) {
            bail!(
                "the server has {} of the {sent} bytes sent",
                arrived.unwrap_or_default()
            );
        }
        if executable {
            let _ = self.stream.site(format!("CHMOD 755 {unfinished}")).await;
        }
        self.replace(&unfinished, full).await
    }

    async fn replace(&mut self, from: &str, to: &str) -> Result<()> {
        let Err(refused) = self.stream_forgetting_listings().rename(from, to).await else {
            return Ok(());
        };
        // Some FTP servers refuse to rename onto a file that exists.
        let deleted_the_file_in_the_way = matches!(refused, FtpError::UnexpectedResponse(_))
            && matches!(self.size_of(to).await, Ok(Some(_)))
            && self.stream_forgetting_listings().rm(to).await.is_ok();
        if !deleted_the_file_in_the_way {
            return Err(refused).into_diagnostic();
        }

        self.stream_forgetting_listings()
            .rename(from, to)
            .await
            .into_diagnostic()
    }
}

fn parent_and_name(path: &str) -> Option<(&str, &str)> {
    match path.rsplit_once('/') {
        _ if path.is_empty() || path == "/" => None,
        Some(("", name)) => Some(("/", name)),
        Some(parent_and_name) => Some(parent_and_name),
        None => Some(("", path)),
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
        let Some(length) = session.size_of(&full).await.wrap_err_with(could_not)? else {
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
        if session.size_of(&unfinished).await?.is_some() {
            session
                .stream_forgetting_listings()
                .rm(&unfinished)
                .await
                .into_diagnostic()?;
        }

        Ok(())
    }

    async fn remove_file(&self, path: &RelativePath) -> Result<()> {
        self.session
            .lock()
            .await
            .stream_forgetting_listings()
            .rm(path_in(&self.folder, path))
            .await
            .into_diagnostic()
            .wrap_err_with(|| format!("could not remove `{path}` from the server"))
    }

    async fn remove_folder_if_empty(&self, path: &RelativePath) -> bool {
        self.session
            .lock()
            .await
            .stream_forgetting_listings()
            .rmdir(path_in(&self.folder, path))
            .await
            .is_ok()
    }

    async fn close(self: Box<Self>) {
        let _ = self.session.into_inner().stream.quit().await;
    }
}
