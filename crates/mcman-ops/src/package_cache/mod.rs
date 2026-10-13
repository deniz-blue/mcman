use std::collections::{HashMap, HashSet};

use futures::{stream, StreamExt, TryStreamExt};
use mcman_io::location::Location;
use mcman_model::{
    lockfile::PackageEntry,
    package::{local::LocalFiles, source::download::Download, FileSource, ResolvedPackageHash},
};
use mcman_output::{Outcome, TaskHandle};
use miette::{bail, miette, Result};

use crate::context::{AppContext, CONCURRENCY};

mod build;
pub mod download;
pub(crate) mod extract;
mod object_file;
mod workspace;

pub use object_file::ObjectFile;

use crate::package_cache::{
    download::{download_object, find_or_copy_into_store},
    extract::extract_files,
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
}

pub async fn cache_packages(
    ctx: &AppContext,
    manifest: &Location,
    entries: &[PackageEntry<'_>],
    parent: &TaskHandle,
) -> Result<CachedPackages> {
    let cached = stream::iter(unique_packages(entries))
        .map(|entry| async move {
            let files = cache_package(ctx, manifest, entry, parent).await?;
            Ok::<_, miette::Report>((entry.id.clone(), files))
        })
        .buffered(CONCURRENCY)
        .try_collect()
        .await?;

    Ok(CachedPackages(cached))
}

fn unique_packages<'e>(entries: &'e [PackageEntry<'e>]) -> Vec<&'e PackageEntry<'e>> {
    let mut seen = HashSet::new();

    entries
        .iter()
        .filter(|entry| seen.insert(&entry.id))
        .collect()
}

async fn cache_package(
    ctx: &AppContext,
    manifest: &Location,
    entry: &PackageEntry<'_>,
    parent: &TaskHandle,
) -> Result<Vec<ObjectFile>> {
    if let Some(files) = cached_files(ctx, &entry.id).await? {
        parent
            .task(entry.label.clone())
            .finish(Outcome::Skipped, None);

        return Ok(files);
    }

    let objects = match &entry.package.source {
        FileSource::Downloads(downloads) => download_files(ctx, downloads, parent).await?,
        FileSource::Build(built) => {
            let task = parent.task(entry.label.clone());
            build_in_workspace(ctx, &entry.label, &entry.id, built, task).await?
        }
        FileSource::ArchiveEntries(files) => {
            let Some(include) = entry.include else {
                bail!(
                    "`{}` has an `extract` package, which only an include can have",
                    entry.label
                );
            };
            let task = parent.task(entry.label.clone());
            extract_files(ctx, manifest, include, files, task).await?
        }
        FileSource::LocalFiles(local) => store_local_files(ctx, manifest, local).await?,
    };

    ctx.store
        .packages()
        .write_record(&entry.id.0, &objects)
        .await?;

    Ok(objects)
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

async fn download_files(
    ctx: &AppContext,
    downloads: &[Download],
    parent: &TaskHandle,
) -> Result<Vec<ObjectFile>> {
    let mut stored = Vec::new();

    for download in downloads {
        stored.push(ObjectFile {
            path: download.path.clone(),
            object: download_object(ctx, download, parent).await?,
            executable: false,
        });
    }

    Ok(stored)
}

async fn store_local_files(
    ctx: &AppContext,
    manifest: &Location,
    local: &LocalFiles,
) -> Result<Vec<ObjectFile>> {
    let mut stored = Vec::new();

    for file in &local.files {
        let source = manifest.join(&local.folder.join(&file.from).to_string_lossy())?;

        stored.push(ObjectFile {
            path: file.path.clone(),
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
