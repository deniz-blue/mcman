use std::{collections::HashSet, pin::pin, process::Stdio, sync::Mutex};

use async_trait::async_trait;
use mcman_io::relative_path::RelativePath;
use miette::{miette, IntoDiagnostic, Result, WrapErr};
use openssh_sftp_client::{
    error::SftpErrorKind, file::TokioCompatFile, metadata::MetaData, Error as SftpError, Sftp,
    SftpOptions,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
};

use crate::{
    context::CONCURRENCY,
    publish::{
        destination::SshDestination,
        remote::{folders_above, path_in, RemoteEntry, RemoteFolder, READ_AT_ONCE, UNFINISHED},
    },
};

// What OpenSSH's own `sftp` passes to `ssh`, plus a host key check that no config file can turn off.
const SSH_OPTIONS: &[&str] = &[
    "-oForwardAgent=no",
    "-oForwardX11=no",
    "-oPermitLocalCommand=no",
    "-oClearAllForwardings=yes",
    "-oRemoteCommand=none",
    "-oRequestTTY=no",
    "-oStrictHostKeyChecking=ask",
];

pub(crate) struct SshFolder {
    sftp: Sftp,
    ssh: Child,
    folder: String,
    made_folders: Mutex<HashSet<String>>,
}

impl SshFolder {
    pub async fn connect(destination: &SshDestination, may_ask: bool) -> Result<Self> {
        let mut command = Command::new("ssh");
        command.args(SSH_OPTIONS);
        if !may_ask {
            command.arg("-oBatchMode=yes");
        }
        if let Some(port) = destination.port {
            command.arg("-p").arg(port.to_string());
        }
        if let Some(user) = &destination.user {
            command.arg("-l").arg(user);
        }
        command
            .args(["-s", "--"])
            .arg(&destination.host)
            .arg("sftp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true);

        let mut ssh = command
            .spawn()
            .into_diagnostic()
            .wrap_err("could not start `ssh`, which publishing over SSH uses")?;
        let input = ssh.stdin.take().expect("ssh's input is piped");
        let output = ssh.stdout.take().expect("ssh's output is piped");

        match Sftp::new(input, output, SftpOptions::default()).await {
            Ok(sftp) => Ok(Self {
                sftp,
                ssh,
                folder: destination.folder.clone(),
                made_folders: Mutex::default(),
            }),
            Err(_) => {
                let _ = ssh.wait().await;
                Err(miette!(
                    "ssh could not open a file session on `{}`",
                    destination.host
                ))
            }
        }
    }

    fn full(&self, path: &RelativePath) -> String {
        path_in(&self.folder, path)
    }

    async fn metadata(&self, full: &str) -> Result<Option<MetaData>> {
        match self.sftp.fs().metadata(full).await {
            Ok(found) => Ok(Some(found)),
            Err(SftpError::SftpError(SftpErrorKind::NoSuchFile, _)) => Ok(None),
            Err(error) => Err(error)
                .into_diagnostic()
                .wrap_err_with(|| format!("could not look at `{full}` on the server")),
        }
    }

    async fn make_folders(&self, full: &str) -> Result<()> {
        for folder in folders_above(full) {
            if self.made_folders().contains(folder) {
                continue;
            }
            if self.metadata(folder).await?.is_none() {
                if let Err(error) = self.sftp.fs().create_dir(folder).await {
                    if self.metadata(folder).await?.is_none() {
                        return Err(error).into_diagnostic().wrap_err_with(|| {
                            format!("could not create `{folder}` on the server")
                        });
                    }
                }
            }
            self.made_folders().insert(folder.to_owned());
        }

        Ok(())
    }

    fn made_folders(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.made_folders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    async fn upload(
        &self,
        full: &str,
        unfinished: &str,
        contents: &mut (dyn AsyncRead + Unpin + Send),
        executable: bool,
    ) -> Result<()> {
        let file = self
            .sftp
            .options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(unfinished)
            .await
            .into_diagnostic()?;
        let mut writer = pin!(TokioCompatFile::new(file));
        tokio::io::copy(contents, &mut writer)
            .await
            .into_diagnostic()?;
        writer.flush().await.into_diagnostic()?;

        let replaced = self.metadata(full).await?;
        let kept = replaced.as_ref().and_then(MetaData::permissions);
        let wanted = match (kept, executable) {
            (kept, false) => kept,
            (kept, true) => {
                let current = match kept {
                    Some(kept) => Some(kept),
                    None => self
                        .metadata(unfinished)
                        .await?
                        .and_then(|found| found.permissions()),
                };
                current.map(|mut permissions| {
                    permissions
                        .set_execute_by_owner(true)
                        .set_execute_by_group(true)
                        .set_execute_by_other(true);
                    permissions
                })
            }
        };
        let mut fs = self.sftp.fs();
        if let Some(permissions) = wanted {
            fs.set_permissions(unfinished, permissions)
                .await
                .into_diagnostic()?;
        }
        if replaced.is_some() && !self.sftp.support_posix_rename() {
            fs.remove_file(full).await.into_diagnostic()?;
        }
        fs.rename(unfinished, full).await.into_diagnostic()
    }
}

#[async_trait]
impl RemoteFolder for SshFolder {
    fn transfers_at_once(&self) -> usize {
        CONCURRENCY
    }

    fn is_encrypted(&self) -> bool {
        true
    }

    async fn entry(&self, path: &RelativePath) -> Result<Option<RemoteEntry>> {
        let found = self.metadata(&self.full(path)).await?;

        Ok(found.map(|found| RemoteEntry {
            is_file: found.file_type().is_some_and(|kind| kind.is_file()),
            length: found.len().unwrap_or_default(),
            modified: found
                .modified()
                .map_or(0, |time| i64::from(time.into_raw())),
            executable: found.permissions().is_some_and(|permissions| {
                permissions.execute_by_owner()
                    || permissions.execute_by_group()
                    || permissions.execute_by_other()
            }),
        }))
    }

    async fn read(
        &self,
        path: &RelativePath,
        chunk: &mut (dyn for<'a> FnMut(&'a [u8]) + Send),
    ) -> Result<()> {
        let full = self.full(path);
        let could_not = || format!("could not read `{full}` on the server");
        let file = self
            .sftp
            .open(&full)
            .await
            .into_diagnostic()
            .wrap_err_with(could_not)?;
        let mut reader = pin!(TokioCompatFile::new(file));
        let mut buffer = vec![0; READ_AT_ONCE];

        loop {
            let read = reader
                .read(&mut buffer)
                .await
                .into_diagnostic()
                .wrap_err_with(could_not)?;
            if read == 0 {
                return Ok(());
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
        let full = self.full(path);
        self.make_folders(&full).await?;

        self.upload(&full, &format!("{full}{UNFINISHED}"), contents, executable)
            .await
            .wrap_err_with(|| format!("could not upload `{path}`"))
    }

    async fn discard_unfinished_write(&self, path: &RelativePath) -> Result<()> {
        let unfinished = format!("{}{UNFINISHED}", self.full(path));
        if self.metadata(&unfinished).await?.is_some() {
            self.sftp
                .fs()
                .remove_file(&unfinished)
                .await
                .into_diagnostic()?;
        }

        Ok(())
    }

    async fn remove_file(&self, path: &RelativePath) -> Result<()> {
        self.sftp
            .fs()
            .remove_file(self.full(path))
            .await
            .into_diagnostic()
            .wrap_err_with(|| format!("could not remove `{path}` from the server"))
    }

    async fn remove_folder_if_empty(&self, path: &RelativePath) -> bool {
        self.sftp.fs().remove_dir(self.full(path)).await.is_ok()
    }

    async fn close(mut self: Box<Self>) {
        let _ = self.sftp.close().await;
        let _ = self.ssh.wait().await;
    }
}
