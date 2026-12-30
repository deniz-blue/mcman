use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use mcman_io::relative_path::RelativePath;
use mcman_output::{Amount, Outcome, TaskHandle, TaskReporter};
use mcman_store::ObjectKey;
use miette::{bail, IntoDiagnostic, Result, WrapErr};

use crate::{
    context::{AppContext, Credentials, CONCURRENCY},
    install::{
        holds_recorded, InstalledTarget, InstalledTargets, PathContent, PutAction, Replaceable,
        STATE_FILE_NAME,
    },
    package_cache::ObjectFile,
    project::BuiltTarget,
    publish::{
        destination::ServerDestination,
        ftp::FtpFolder,
        record::Uploaded,
        remote::{RemoteEntry, RemoteFolder},
        ssh::SshFolder,
    },
    resolve::concurrency::join_at_most,
};

pub type PasswordPrompt = dyn Fn(&str) -> Result<String> + Send + Sync;

pub struct Server {
    folder: Box<dyn RemoteFolder>,
    destination: ServerDestination,
}

pub struct Upload {
    pub new: Vec<ObjectFile>,
    pub changed: Vec<ObjectFile>,
    pub changed_there: Vec<ObjectFile>,
    pub left_alone: Vec<RelativePath>,
    pub removed: Vec<RelativePath>,
    server: Server,
    target: String,
    files: Vec<ObjectFile>,
    installed: InstalledTargets,
    state_there: Option<String>,
    record: Uploaded,
    record_path: PathBuf,
}

#[derive(Default)]
struct Comparison {
    new: Vec<ObjectFile>,
    changed: Vec<ObjectFile>,
    changed_there: Vec<ObjectFile>,
    left_alone: Vec<RelativePath>,
    removed: Vec<RelativePath>,
    record: Uploaded,
}

impl Comparison {
    async fn sort_built_files(
        &mut self,
        folder: &dyn RemoteFolder,
        built: &BuiltTarget,
        replaceable: Replaceable<'_>,
    ) -> Result<()> {
        let record = &self.record;
        let standings = join_at_most(
            CONCURRENCY,
            built
                .files
                .iter()
                .map(|file| standing(folder, file, replaceable, record)),
        )
        .await;

        let mut there = Vec::new();
        for (file, standing) in built.files.iter().zip(standings) {
            match standing? {
                Standing::NotThere => self.new.push(file.clone()),
                Standing::AlreadyThere(entry) => there.push((file, entry)),
                Standing::Replaceable => self.changed.push(file.clone()),
                Standing::ChangedThere if built.left_to_players.contains(&file.path) => {
                    self.left_alone.push(file.path.clone());
                }
                Standing::ChangedThere => self.changed_there.push(file.clone()),
                Standing::NotAFile => self.left_alone.push(file.path.clone()),
            }
        }
        for (file, entry) in there {
            self.record.remember(&file.path, entry, &file.object.key);
        }

        Ok(())
    }

    async fn sort_stale_files(
        &mut self,
        folder: &dyn RemoteFolder,
        built: &[ObjectFile],
        recorded: &[ObjectFile],
    ) -> Result<()> {
        let wanted: HashSet<&RelativePath> = built.iter().map(|file| &file.path).collect();
        let mut stale: Vec<&RelativePath> = recorded
            .iter()
            .map(|file| &file.path)
            .filter(|path| !wanted.contains(path))
            .collect();
        stale.sort();
        stale.dedup();

        for path in stale {
            match folder.entry(path).await? {
                None => {}
                Some(entry) if entry.is_file => {
                    let found = content(folder, path, entry.executable).await?;
                    if holds_recorded(&found, path, recorded) {
                        self.removed.push(path.clone());
                    } else {
                        self.left_alone.push(path.clone());
                    }
                }
                Some(_) => self.left_alone.push(path.clone()),
            }
        }

        Ok(())
    }
}

fn installed_according_to(
    state_there: Option<&str>,
    destination: &ServerDestination,
) -> Result<InstalledTargets> {
    let Some(text) = state_there else {
        return Ok(InstalledTargets::default());
    };
    let shown = format!("{destination}/{}", state_path());

    Ok(InstalledTargets::from_state_file(Path::new(&shown), text)?)
}

fn refuse_backslashes(built: &[ObjectFile], recorded: &[ObjectFile]) -> Result<()> {
    let mut files = built.iter().chain(recorded);
    if let Some(file) = files.find(|file| file.path.to_string().contains('\\')) {
        bail!(
            "`{}` has a backslash in its name, which a Windows server reads as a folder separator",
            file.path
        );
    }

    Ok(())
}

enum Standing {
    NotThere,
    AlreadyThere(RemoteEntry),
    Replaceable,
    ChangedThere,
    NotAFile,
}

impl Server {
    pub async fn connect(
        destination: ServerDestination,
        credentials: &Credentials,
        ask_password: Option<&PasswordPrompt>,
    ) -> Result<Self> {
        let folder: Box<dyn RemoteFolder> = match &destination {
            ServerDestination::Ssh(ssh) => {
                Box::new(SshFolder::connect(ssh, ask_password.is_some()).await?)
            }
            ServerDestination::Ftp(ftp) => Box::new(
                FtpFolder::connect(ftp, credentials.ftp_password.as_deref(), ask_password).await?,
            ),
        };

        Ok(Self {
            folder,
            destination,
        })
    }

    pub async fn compare(
        self,
        ctx: &AppContext,
        built: BuiltTarget,
        reporter: &TaskReporter,
    ) -> Result<Upload> {
        let _task = reporter.task("Comparing");
        let state_path = state_path();
        if built.files.iter().any(|file| file.path == state_path) {
            bail!("`{}` has a file named `{state_path}`", built.name);
        }

        let folder = self.folder.as_ref();
        let state_there = match folder.entry(&state_path).await? {
            Some(_) => Some(text_of(folder, &state_path).await?),
            None => None,
        };
        let installed = installed_according_to(state_there.as_deref(), &self.destination)?;
        let before = installed.get(&built.name);
        let recorded = before.map_or(&[][..], |before| &before.files);
        refuse_backslashes(&built.files, recorded)?;
        let overwritten = match before {
            Some(_) => built.overwritten.clone(),
            None => HashSet::new(),
        };
        let record_path = ctx
            .store
            .uploaded_files_path(&built.name, &self.destination.to_string());
        let replaceable = Replaceable {
            recorded,
            overwritten: &overwritten,
        };
        let mut found = Comparison {
            record: Uploaded::load(&record_path).await,
            ..Comparison::default()
        };
        found.sort_built_files(folder, &built, replaceable).await?;
        found
            .sort_stale_files(folder, &built.files, recorded)
            .await?;
        let Comparison {
            new,
            changed,
            changed_there,
            left_alone,
            removed,
            record,
        } = found;

        Ok(Upload {
            new,
            changed,
            changed_there,
            left_alone,
            removed,
            server: self,
            target: built.name,
            files: built.files,
            installed,
            state_there,
            record,
            record_path,
        })
    }
}

impl Upload {
    pub fn destination(&self) -> &ServerDestination {
        &self.server.destination
    }

    pub fn replace_changed_there(&mut self, path: &RelativePath) {
        if let Some(at) = self
            .changed_there
            .iter()
            .position(|file| file.path == *path)
        {
            self.changed.push(self.changed_there.remove(at));
        }
    }

    pub fn changes_no_files(&self) -> bool {
        self.new.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }

    pub fn is_up_to_date(&self) -> Result<bool> {
        Ok(self.changes_no_files() && Some(self.state_after()?) == self.state_there)
    }

    pub fn is_unencrypted(&self) -> bool {
        !self.server.folder.is_encrypted()
    }

    pub async fn close(self) {
        self.server.folder.close().await;
    }

    pub async fn run(self, ctx: &AppContext, reporter: &TaskReporter) -> Result<()> {
        self.upload_and_remove(ctx, reporter)
            .await
            .wrap_err("the upload did not finish; running the same command again carries on")
    }

    async fn upload_and_remove(mut self, ctx: &AppContext, reporter: &TaskReporter) -> Result<()> {
        let parent = reporter.task("Uploading");
        let folder = self.server.folder.as_ref();
        let writes: Vec<&ObjectFile> = self.new.iter().chain(&self.changed).collect();
        let mut on_server = self.state_there.clone();

        if !writes.is_empty() {
            let mut either = self.recorded();
            either.extend(writes.iter().map(|file| (*file).clone()));
            let during = self.state_with(either)?;
            put_state(folder, &mut on_server, during).await?;
        }

        let uploads = join_at_most(
            folder.transfers_at_once(),
            writes.iter().map(|file| upload(ctx, folder, file, &parent)),
        )
        .await;
        for (file, uploaded) in writes.iter().zip(uploads) {
            if let Some(entry) = uploaded? {
                self.record.remember(&file.path, entry, &file.object.key);
            }
        }

        for path in &self.removed {
            let task = parent.task(path.to_string());
            folder.remove_file(path).await?;
            self.record.forget(path);
            task.finish(Outcome::Removed, None);
        }
        for path in &self.removed {
            let mut emptied = path.parent();
            while let Some(path) = emptied.filter(|path| !path.is_root()) {
                if !folder.remove_folder_if_empty(&path).await {
                    break;
                }
                emptied = path.parent();
            }
        }
        for file in self.recorded() {
            if !self.files.iter().any(|wanted| wanted.path == file.path) {
                folder.discard_unfinished_write(&file.path).await?;
            }
        }

        let after = self.state_after()?;
        put_state(folder, &mut on_server, after).await?;
        self.record.save(&self.record_path).await;
        drop(parent);
        self.close().await;

        Ok(())
    }

    fn recorded(&self) -> Vec<ObjectFile> {
        self.installed
            .get(&self.target)
            .map(|before| before.files.clone())
            .unwrap_or_default()
    }

    fn state_after(&self) -> Result<String> {
        self.state_with(self.files.clone())
    }

    fn state_with(&self, files: Vec<ObjectFile>) -> Result<String> {
        let mut installed = self.installed.clone();
        installed.set(InstalledTarget {
            name: self.target.clone(),
            root: PathBuf::from("."),
            files,
            files_before_first_build: Vec::new(),
            left_out_for_own_mods: Vec::new(),
        });

        Ok(installed.to_state_file(state_path().as_path())?)
    }
}

fn state_path() -> RelativePath {
    RelativePath::parse(STATE_FILE_NAME).expect("a file name is a relative path")
}

async fn standing(
    folder: &dyn RemoteFolder,
    file: &ObjectFile,
    replaceable: Replaceable<'_>,
    record: &Uploaded,
) -> Result<Standing> {
    let Some(entry) = folder.entry(&file.path).await? else {
        return Ok(Standing::NotThere);
    };
    if !entry.is_file {
        return Ok(Standing::NotAFile);
    }
    let executable = file.executable && entry.executable;
    if executable == file.executable && record.looks_unchanged(&file.path, entry, &file.object.key)
    {
        return Ok(Standing::AlreadyThere(entry));
    }

    let found = content(folder, &file.path, executable).await?;

    Ok(match replaceable.put_action(&found, file) {
        PutAction::AlreadyThere => Standing::AlreadyThere(entry),
        PutAction::Write => Standing::Replaceable,
        PutAction::Keep => Standing::ChangedThere,
    })
}

async fn content(
    folder: &dyn RemoteFolder,
    path: &RelativePath,
    executable: bool,
) -> Result<PathContent> {
    let mut hasher = blake3::Hasher::new();
    folder
        .read(path, &mut |chunk| {
            hasher.update(chunk);
        })
        .await?;

    Ok(PathContent::File {
        key: ObjectKey(hasher.finalize()),
        executable,
    })
}

async fn text_of(folder: &dyn RemoteFolder, path: &RelativePath) -> Result<String> {
    let mut bytes = Vec::new();
    folder
        .read(path, &mut |chunk| bytes.extend_from_slice(chunk))
        .await?;

    String::from_utf8(bytes)
        .into_diagnostic()
        .wrap_err_with(|| format!("`{path}` on the server is not text"))
}

async fn put_state(
    folder: &dyn RemoteFolder,
    on_server: &mut Option<String>,
    text: String,
) -> Result<()> {
    if on_server.as_ref() != Some(&text) {
        folder
            .write(&state_path(), &mut text.as_bytes(), false)
            .await?;
        *on_server = Some(text);
    }

    Ok(())
}

async fn upload(
    ctx: &AppContext,
    folder: &dyn RemoteFolder,
    file: &ObjectFile,
    parent: &TaskHandle,
) -> Result<Option<RemoteEntry>> {
    let task = parent.task(file.path.to_string());
    let source = ctx.store.objects().path(&file.object.key);
    let mut contents = tokio::fs::File::open(&source)
        .await
        .into_diagnostic()
        .wrap_err_with(|| format!("could not read `{}`", source.display()))?;
    folder
        .write(&file.path, &mut contents, file.executable)
        .await?;
    let entry = folder.entry(&file.path).await?;
    task.finish(Outcome::Uploaded, Some(Amount::Bytes(file.object.size)));

    Ok(entry)
}
