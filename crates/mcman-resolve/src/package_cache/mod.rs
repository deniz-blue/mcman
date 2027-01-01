use std::collections::{HashMap, HashSet};

use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    lockfile::PackageEntry,
    package::{
        artifact::PackageArtifact, folder::PinnedFolder, source::PinnedInput, ResolvedPackageHash,
    },
};
use mcman_output::{TaskHandle, TaskReporter};
use miette::{bail, miette, Result};

use crate::{
    affected_targets::bracketed_unless_all,
    broken::{BrokenEntries, BrokenEntry},
    concurrency::join_at_most,
    context::{AppContext, CONCURRENCY},
};

mod build;
pub mod download;
pub(crate) mod extract;
pub mod object_file;
mod workspace;

use crate::package_cache::object_file::ObjectFile;
use crate::package_cache::{
    download::{download_object, find_or_copy_into_store},
    extract::extract_artifacts,
    workspace::build_in_workspace,
};

pub struct CachedPackages(HashMap<ResolvedPackageHash, Vec<ObjectFile>>);

impl CachedPackages {
    pub fn files_of(&self, entry: &PackageEntry<'_>) -> Result<&[ObjectFile]> {
        self.0
            .get(&entry.id)
            .map(Vec::as_slice)
            .ok_or_else(|| miette!("`{}` is missing from the package cache", entry.label))
    }

    pub fn find_file(&self, entry: &PackageEntry<'_>, path: &RelativePath) -> Option<&ObjectFile> {
        self.0
            .get(&entry.id)?
            .iter()
            .find(|file| file.path == *path)
    }
}

pub struct TargetPackages<'a> {
    pub manifest: Location,
    pub targets: &'a [(&'a str, Vec<PackageEntry<'a>>)],
    pub target_count: usize,
}

impl TargetPackages<'_> {
    pub async fn cache(
        &self,
        ctx: &AppContext,
        is_wanted: impl Fn(&PackageEntry<'_>) -> bool,
        reporter: &TaskReporter,
        broken: &mut BrokenEntries,
    ) -> CachedPackages {
        let parent = &reporter.task("Preparing");
        let wanted = self
            .targets
            .iter()
            .flat_map(|(_, entries)| entries)
            .filter(|entry| is_wanted(entry));
        let tasks = unique_packages(wanted).into_iter().map(|entry| {
            let note = bracketed_unless_all(&self.users_of(&entry.id), self.target_count);

            async move {
                let cached = cache_package(ctx, &self.manifest, entry, parent, note).await;

                (entry, cached)
            }
        });
        let results = join_at_most(CONCURRENCY, tasks).await;

        let mut cached = HashMap::new();
        for (entry, result) in results {
            match result {
                Ok(files) => {
                    cached.insert(entry.id.clone(), files);
                }
                Err(error) => broken.push(BrokenEntry {
                    name: entry.label.clone(),
                    targets: self
                        .users_of(&entry.id)
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                    error: error.wrap_err(format!("could not fetch `{}`", entry.label)),
                }),
            }
        }

        CachedPackages(cached)
    }

    fn users_of(&self, id: &ResolvedPackageHash) -> Vec<&str> {
        self.targets
            .iter()
            .filter(|(_, entries)| entries.iter().any(|entry| entry.id == *id))
            .map(|(target, _)| *target)
            .collect()
    }
}

pub async fn packages_in_store(
    ctx: &AppContext,
    entries: &[PackageEntry<'_>],
) -> Result<Option<CachedPackages>> {
    let mut cached = HashMap::new();

    for entry in unique_packages(entries) {
        let Some(files) = cached_files(ctx, &entry.id).await? else {
            return Ok(None);
        };
        cached.insert(entry.id.clone(), files);
    }

    Ok(Some(CachedPackages(cached)))
}

fn unique_packages<'a, 'e: 'a>(
    entries: impl IntoIterator<Item = &'a PackageEntry<'e>>,
) -> Vec<&'a PackageEntry<'e>> {
    let mut seen = HashSet::new();

    entries
        .into_iter()
        .filter(|entry| seen.insert(&entry.id))
        .collect()
}

pub async fn cache_package(
    ctx: &AppContext,
    manifest: &Location,
    entry: &PackageEntry<'_>,
    parent: &TaskHandle,
    note: Option<String>,
) -> Result<Vec<ObjectFile>> {
    if let Some(files) = cached_files(ctx, &entry.id).await? {
        return Ok(files);
    }

    let package = entry.package;
    let needs_workspace = package.recipe.build.is_some()
        || package
            .inputs
            .iter()
            .any(|input| matches!(input, PinnedInput::Git(_)));

    let objects = if needs_workspace {
        let task = row_of(entry, parent, note.as_deref());
        build_in_workspace(ctx, manifest, entry, task).await?
    } else {
        store_without_workspace(ctx, manifest, entry, parent, note.as_deref()).await?
    };

    ctx.store
        .packages()
        .write_record(&entry.id.0, &objects)
        .await?;

    Ok(objects)
}

fn row_of(entry: &PackageEntry<'_>, parent: &TaskHandle, note: Option<&str>) -> TaskHandle {
    let task = parent.task(entry.label.clone());
    if let Some(note) = note {
        task.annotate(note);
    }

    task
}

async fn cached_files(
    ctx: &AppContext,
    id: &ResolvedPackageHash,
) -> Result<Option<Vec<ObjectFile>>> {
    let Some(objects) = ctx
        .store
        .packages()
        .read_record::<Vec<ObjectFile>>(&id.0)
        .await?
    else {
        return Ok(None);
    };

    if !all_in_store(ctx, &objects).await? {
        return Ok(None);
    }

    Ok(Some(objects))
}

async fn store_without_workspace(
    ctx: &AppContext,
    manifest: &Location,
    entry: &PackageEntry<'_>,
    parent: &TaskHandle,
    note: Option<&str>,
) -> Result<Vec<ObjectFile>> {
    let mut input_files = Vec::new();
    let mut archives = Vec::new();

    for input in &entry.package.inputs {
        match input {
            PinnedInput::Download(download) => input_files.push(ObjectFile {
                path: download.path.clone(),
                object: download_object(ctx, download, parent).await?,
                executable: false,
            }),
            PinnedInput::Folder(folder) => {
                input_files.extend(store_folder_files(ctx, manifest, folder).await?);
            }
            PinnedInput::Archive(archive) => archives.push(archive),
            PinnedInput::Text(text) => input_files.push(ObjectFile {
                path: text.path.clone(),
                object: ctx
                    .store
                    .objects()
                    .put_bytes(text.contents.as_bytes())
                    .await?,
                executable: false,
            }),
            PinnedInput::Profile(profile) => {
                let text = ctx.fabric_profile_text(profile).await?;
                input_files.push(ObjectFile {
                    path: profile.path.clone(),
                    object: ctx.store.objects().put_bytes(text.as_bytes()).await?,
                    executable: false,
                });
            }
            PinnedInput::Git(_) => {
                bail!(
                    "`{}` has a `git` input, which needs a workspace",
                    entry.label
                );
            }
        }
    }

    let artifacts = &entry.package.recipe.artifacts;
    if artifacts.is_empty() {
        return Ok(input_files);
    }

    let mut files = Vec::new();
    let mut in_archive: Vec<PackageArtifact> = Vec::new();
    for artifact in artifacts {
        match input_files.iter().find(|file| file.path == artifact.from) {
            Some(file) => files.push(ObjectFile {
                path: artifact.destination(),
                ..file.clone()
            }),
            None => in_archive.push(artifact.clone()),
        }
    }

    match (archives.as_slice(), in_archive.first()) {
        (_, None) => {}
        ([archive], Some(_)) => {
            let task = row_of(entry, parent, note);
            files.extend(extract_artifacts(ctx, manifest, archive, &in_archive, task).await?);
        }
        (_, Some(missing)) => {
            bail!("`{}` has no input file `{}`", entry.label, missing.from);
        }
    }

    Ok(files)
}

async fn store_folder_files(
    ctx: &AppContext,
    manifest: &Location,
    folder: &PinnedFolder,
) -> Result<Vec<ObjectFile>> {
    let mut stored = Vec::new();

    for file in &folder.files {
        let source = manifest.join(&folder.location_of(file))?;

        stored.push(ObjectFile {
            path: file.destination.clone(),
            object: find_or_copy_into_store(ctx, &source, Some(&file.checksums)).await?,
            executable: file.executable,
        });
    }

    Ok(stored)
}

async fn all_in_store(ctx: &AppContext, files: &[ObjectFile]) -> Result<bool> {
    for file in files {
        if !ctx.store.objects().exists(&file.object.key).await? {
            return Ok(false);
        }
    }

    Ok(true)
}
