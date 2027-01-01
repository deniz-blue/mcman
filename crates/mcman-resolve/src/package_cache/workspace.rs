use std::path::Path;

use mcman_io::{
    fs::{
        create_directory, files_under, is_executable, make_executable, metadata_if_exists,
        write_atomically,
    },
    location::Location,
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{git::GitAddon, AddonSource},
    lockfile::{Entry, File},
    target::{DeclaredAs, TargetEntry},
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{bail, miette, Diagnostic, IntoDiagnostic, Result};
use thiserror::Error;

use crate::{
    addon::AddonBuild,
    context::AppContext,
    package_cache::{
        build::{
            execute::ExecuteError,
            git::{copy_out, fetch_git, Checkout},
            log::BuildLog,
            run_build,
        },
        fetch::EntryFetch,
        object_file::ObjectFile,
    },
};

const NO_PROFILES: &str = "{\"profiles\":{}}";

#[derive(Debug, Error, Diagnostic)]
#[error("building `{label}`")]
struct BuildError {
    label: String,
    #[source]
    #[diagnostic_source]
    source: ExecuteError,
}

impl BuildError {
    fn of(label: &str, source: ExecuteError) -> Self {
        Self {
            label: label.to_owned(),
            source,
        }
    }
}

struct Workspace<'a> {
    folder: &'a Path,
    log: BuildLog,
    fetch: EntryFetch<'a>,
}

pub async fn build_in_workspace(
    ctx: &AppContext,
    manifest: &Location,
    entry: &TargetEntry,
    build: Option<AddonBuild>,
    task: TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let folder = ctx.store.tmp()?;
    let log_path = ctx.store.packages().log_path(&entry.package_cache_key().0);
    let mut workspace = Workspace {
        folder: folder.path(),
        log: BuildLog::new(log_path),
        fetch: EntryFetch {
            ctx,
            manifest,
            entry,
            parent: &task,
        },
    };
    workspace.fetch_inputs().await?;

    if let Some(build) = build {
        if let Some(profile) = build.launcher_profile {
            write_atomically(&workspace.folder.join(profile), NO_PROFILES.as_bytes()).await?;
        }
        run_build(&build.steps, workspace.folder, &mut workspace.log, &task)
            .await
            .map_err(|source| BuildError::of(&entry.label, source))?;
    }

    let files = store_outputs(ctx, entry, workspace.folder).await?;
    let size: u64 = files.iter().map(|file| file.object.size).sum();
    task.finish(Outcome::Built, Some(Amount::Bytes(size)));

    Ok(files)
}

impl Workspace<'_> {
    async fn fetch_inputs(&mut self) -> Result<()> {
        let entry = self.fetch.entry;
        match (&entry.declared_as, &entry.resolved.addon) {
            (DeclaredAs::Use, Some(AddonSource::Git(_))) => self.fetch_input(&entry.resolved).await,
            (DeclaredAs::Use | DeclaredAs::Package(_), _) => {
                for input in entry.resolved.input.values() {
                    self.fetch_input(input).await?;
                }

                Ok(())
            }
            (DeclaredAs::Include(_), _) => Err(miette!("`{}` has nothing to build", entry.label)),
        }
    }

    async fn fetch_input(&mut self, input: &Entry) -> Result<()> {
        let into = self.folder.join(&input.directory);
        if let Some(AddonSource::Git(addon)) = &input.addon {
            let Some(commit) = &addon.rev else {
                bail!("`{}` has no commit locked", addon.url);
            };

            return self.take_from_repository(addon, commit, &into).await;
        }

        for file in &input.output {
            self.write(input.addon.as_ref(), file, &into).await?;
        }

        Ok(())
    }

    async fn take_from_repository(
        &mut self,
        addon: &GitAddon,
        commit: &str,
        into: &Path,
    ) -> Result<()> {
        let ctx = self.fetch.ctx;
        let clones = &ctx.git_clones;
        let clone = clones.of(&ctx.store, &addon.url, commit).await?;
        let checked_out = clone.checked_out(addon.path.as_path()).await?;
        create_directory(into).await?;
        if !addon.path.is_root() {
            return copy_out(&checked_out.join(&addon.path), into).await;
        }
        let from = checked_out.to_string_lossy();
        let checkout = Checkout {
            url: &addon.url,
            from: &from,
            commit,
        };

        fetch_git(checkout, into, &mut self.log, self.fetch.parent)
            .await
            .map_err(|source| BuildError::of(&self.fetch.entry.label, source).into())
    }

    async fn write(&self, addon: Option<&AddonSource>, file: &File, into: &Path) -> Result<()> {
        let stored = self.fetch.file_of_addon(addon, file).await?;
        let destination = into.join(&file.path);
        let objects = self.fetch.ctx.store.objects();
        objects.copy(&stored.object.key, &destination).await?;

        if stored.executable {
            make_executable(&destination).await?;
        }

        Ok(())
    }
}

/// Installers write a log named after themselves next to what they install.
async fn store_outputs(
    ctx: &AppContext,
    entry: &TargetEntry,
    workspace: &Path,
) -> Result<Vec<ObjectFile>> {
    let mut files = Vec::new();
    let input_logs: Vec<String> = entry
        .resolved
        .input_downloads()
        .filter_map(|download| Some(format!("{}.log", download.path.file_name()?)))
        .collect();
    let input_logs: Vec<&str> = input_logs.iter().map(String::as_str).collect();

    for file in &entry.resolved.output {
        let source = workspace.join(file.source());
        let Some(metadata) = metadata_if_exists(&source).await? else {
            bail!("`{}` left no `{}` behind", entry.label, file.source());
        };

        if !metadata.is_dir() {
            files.push(built_file(ctx, file.path.clone(), &source).await?);
            continue;
        }

        for found in files_under(&source, &input_logs)? {
            let inside = found.strip_prefix(&source).into_diagnostic()?;
            let inside = RelativePath::parse(&inside.to_string_lossy()).into_diagnostic()?;
            files.push(built_file(ctx, file.path.join(&inside), &found).await?);
        }
    }

    Ok(files)
}

async fn built_file(ctx: &AppContext, path: RelativePath, source: &Path) -> Result<ObjectFile> {
    let metadata = tokio::fs::metadata(source).await.into_diagnostic()?;

    Ok(ObjectFile {
        path,
        object: ctx.store.objects().put(source).await?,
        executable: is_executable(&metadata),
    })
}
