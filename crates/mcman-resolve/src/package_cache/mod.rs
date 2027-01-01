use std::collections::{HashMap, HashSet};

use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_model::{
    addons::AddonSource,
    target::{DeclaredAs, PackageCacheKey, TargetEntry},
};
use mcman_output::{TaskHandle, TaskReporter};
use miette::{miette, Result};

use crate::{
    addon::{AddonBuild, ResolveAddon},
    affected_targets::bracketed_unless_all,
    broken::{BrokenEntries, BrokenEntry},
    concurrency::join_at_most,
    context::{AppContext, CONCURRENCY},
};

mod build;
pub mod download;
pub(crate) mod extract;
mod fetch;
pub mod object_file;
mod workspace;

use crate::package_cache::object_file::ObjectFile;
use crate::package_cache::{fetch::EntryFetch, workspace::build_in_workspace};

pub struct CachedPackages(HashMap<PackageCacheKey, Vec<ObjectFile>>);

impl CachedPackages {
    pub fn files_of(&self, entry: &TargetEntry) -> Result<&[ObjectFile]> {
        self.0
            .get(&entry.package_cache_key())
            .map(Vec::as_slice)
            .ok_or_else(|| miette!("`{}` is missing from the package cache", entry.label))
    }

    pub fn find_file(&self, entry: &TargetEntry, path: &RelativePath) -> Option<&ObjectFile> {
        self.0
            .get(&entry.package_cache_key())?
            .iter()
            .find(|file| file.path == *path)
    }
}

pub struct TargetPackages<'a> {
    pub manifest: Location,
    pub targets: &'a [(&'a str, Vec<&'a TargetEntry>)],
    pub target_count: usize,
}

impl TargetPackages<'_> {
    pub async fn cache(
        &self,
        ctx: &AppContext,
        is_wanted: impl Fn(&TargetEntry) -> bool,
        reporter: &TaskReporter,
        broken: &mut BrokenEntries,
    ) -> CachedPackages {
        let parent = &reporter.task("Preparing");
        let wanted = self
            .targets
            .iter()
            .flat_map(|(_, entries)| entries.iter().copied())
            .filter(|entry| is_wanted(entry));
        let tasks = unique_entries(wanted).into_iter().map(|(hash, entry)| {
            let note = bracketed_unless_all(&self.users_of(&hash), self.target_count);

            async move {
                let cached = cache_package(ctx, &self.manifest, entry, parent, note).await;

                (hash, entry, cached)
            }
        });
        let results = join_at_most(CONCURRENCY, tasks).await;

        let mut cached = HashMap::new();
        for (hash, entry, result) in results {
            match result {
                Ok(files) => {
                    cached.insert(hash, files);
                }
                Err(error) => broken.push(BrokenEntry {
                    name: entry.label.clone(),
                    targets: self
                        .users_of(&hash)
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                    error: error.wrap_err(format!("could not fetch `{}`", entry.label)),
                }),
            }
        }

        CachedPackages(cached)
    }

    fn users_of(&self, hash: &PackageCacheKey) -> Vec<&str> {
        self.targets
            .iter()
            .filter(|(_, entries)| {
                entries
                    .iter()
                    .any(|entry| entry.package_cache_key() == *hash)
            })
            .map(|(target, _)| *target)
            .collect()
    }
}

pub async fn packages_in_store(
    ctx: &AppContext,
    entries: &[&TargetEntry],
) -> Result<Option<CachedPackages>> {
    let mut cached = HashMap::new();

    for (hash, _) in unique_entries(entries.iter().copied()) {
        let Some(files) = cached_files(ctx, &hash).await? else {
            return Ok(None);
        };
        cached.insert(hash, files);
    }

    Ok(Some(CachedPackages(cached)))
}

fn unique_entries<'a>(
    entries: impl Iterator<Item = &'a TargetEntry>,
) -> Vec<(PackageCacheKey, &'a TargetEntry)> {
    let mut seen = HashSet::new();

    entries
        .map(|entry| (entry.package_cache_key(), entry))
        .filter(|(hash, _)| seen.insert(hash.clone()))
        .collect()
}

pub async fn cache_package(
    ctx: &AppContext,
    manifest: &Location,
    entry: &TargetEntry,
    parent: &TaskHandle,
    note: Option<String>,
) -> Result<Vec<ObjectFile>> {
    let hash = entry.package_cache_key();
    if let Some(files) = cached_files(ctx, &hash).await? {
        return Ok(files);
    }

    let row = || {
        let task = parent.task(entry.label.clone());
        if let Some(note) = &note {
            task.annotate(note.clone());
        }

        task
    };
    let build = build_of(entry)?;
    let objects = if build.is_some() || checks_out(entry) {
        build_in_workspace(ctx, manifest, entry, build, row()).await?
    } else {
        let fetch = EntryFetch {
            ctx,
            manifest,
            entry,
            parent,
        };

        fetch.outputs(row).await?
    };

    ctx.store.packages().write_record(&hash.0, &objects).await?;

    Ok(objects)
}

fn build_of(entry: &TargetEntry) -> Result<Option<AddonBuild>> {
    Ok(match (&entry.declared_as, &entry.resolved.addon) {
        (DeclaredAs::Use, Some(addon)) => addon.needed_build(&entry.resolved)?,
        (DeclaredAs::Package(_), _) => entry.build().map(|steps| AddonBuild {
            steps: steps.clone(),
            launcher_profile: None,
        }),
        (DeclaredAs::Use, None) | (DeclaredAs::Include(_), _) => None,
    })
}

fn checks_out(entry: &TargetEntry) -> bool {
    let inputs = entry.resolved.input.values();
    let mut held_by_entry = inputs.chain([&entry.resolved]);

    match entry.declared_as {
        DeclaredAs::Use | DeclaredAs::Package(_) => {
            held_by_entry.any(|held| matches!(held.addon, Some(AddonSource::Git(_))))
        }
        DeclaredAs::Include(_) => false,
    }
}

async fn cached_files(ctx: &AppContext, hash: &PackageCacheKey) -> Result<Option<Vec<ObjectFile>>> {
    let Some(objects) = ctx
        .store
        .packages()
        .read_record::<Vec<ObjectFile>>(&hash.0)
        .await?
    else {
        return Ok(None);
    };

    if !all_in_store(ctx, &objects).await? {
        return Ok(None);
    }

    Ok(Some(objects))
}

async fn all_in_store(ctx: &AppContext, files: &[ObjectFile]) -> Result<bool> {
    for file in files {
        if !ctx.store.objects().exists(&file.object.key).await? {
            return Ok(false);
        }
    }

    Ok(true)
}
