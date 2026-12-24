use std::sync::atomic::{AtomicUsize, Ordering};

use futures::{stream, StreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, AddonSource, PackageMeta},
    flat::FlatTarget,
    lockfile::{DeclaredPackage, Locked, LockedAddon, LockedInclude, LockedPackage, LockedTarget},
    manifest::{EntryKind, Include, Package, TargetType},
    package::ResolvedPackage,
    platform::Platform,
    satisfies::Satisfies,
};
use mcman_output::{Amount, TaskHandle};

use crate::{
    context::{AppContext, CONCURRENCY},
    resolve::{
        addon::resolve_addon,
        include::resolve_include,
        package::{recipe_of, reread_local_inputs, resolve_package},
        platform::resolve_platforms,
        reuse::{EntryName, TargetRows},
        FetchedThisRun, LockfileReuse, ProviderError, ResolveError, Resolved,
    },
};

pub struct TargetResolution {
    pub lock: Option<LockedTarget>,
    pub errors: Vec<FailedEntry>,
    pub reused_entries: usize,
}

pub struct FailedEntry {
    pub name: String,
    pub error: ResolveError,
}

struct EntryResolution<D> {
    name: String,
    resolved: Result<Locked<D>, ResolveError>,
    held: Option<Locked<D>>,
}

pub async fn resolve_target(
    ctx: &AppContext,
    manifest: &Location,
    target: &FlatTarget,
    locked: Option<&LockedTarget>,
    reuse: &LockfileReuse,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> TargetResolution {
    let reused_entries = AtomicUsize::new(0);
    let rows = TargetRows {
        phase: parent,
        target: &target.target.name,
        reused_entries: &reused_entries,
    };
    let held = locked.filter(|locked| locked.kind == target.target.kind);
    let held_platforms = held.map_or(&[][..], |held| held.platforms.as_slice());
    let requested = &target.scope.platforms;
    let mut errors = Vec::new();
    let platforms = match resolve_platforms(ctx, requested, held_platforms, reuse, &rows).await {
        Ok(platforms) => platforms,
        Err(failed) => {
            errors.extend(failed.into_iter().map(|error| FailedEntry {
                name: "platform".to_owned(),
                error,
            }));
            if reuse.resolves() {
                return TargetResolution {
                    lock: locked.cloned(),
                    errors,
                    reused_entries: reused_entries.load(Ordering::Relaxed),
                };
            }

            held_platforms.to_vec()
        }
    };
    let empty = LockedTarget::default();
    let reusable = held.filter(|held| !reuse.resolves() || held.platforms == platforms);
    let held = reusable.unwrap_or(&empty);

    let resolver = TargetResolver {
        ctx,
        manifest,
        platforms: &platforms,
        kind: target.target.kind,
        reuse,
        this_run,
        rows,
    };

    let addons = resolver
        .resolve_addons(target.scope.addons(), &held.addons)
        .await;
    let addons = resolved_or_held(addons, &mut errors);
    let includes = resolver
        .resolve_includes(&target.scope.includes, &held.includes)
        .await;
    let includes = resolved_or_held(includes, &mut errors);
    let packages = resolver
        .resolve_packages(target.scope.packages(), &held.packages)
        .await;
    let packages = resolved_or_held(packages, &mut errors);

    let resolved = LockedTarget {
        name: target.target.name.clone(),
        kind: target.target.kind,
        platforms,
        addons,
        includes,
        packages,
        meta: target.scope.meta.clone(),
    };
    let lock = match locked {
        Some(locked) if reusable.is_none() && !errors.is_empty() => locked.clone(),
        _ => resolved,
    };

    TargetResolution {
        lock: Some(lock),
        errors,
        reused_entries: reused_entries.load(Ordering::Relaxed),
    }
}

fn resolved_or_held<D>(
    entries: Vec<EntryResolution<D>>,
    errors: &mut Vec<FailedEntry>,
) -> Vec<Locked<D>> {
    entries
        .into_iter()
        .filter_map(|entry| {
            entry.resolved.map(Some).unwrap_or_else(|error| {
                let name = entry.name;
                errors.push(FailedEntry { name, error });
                entry.held
            })
        })
        .collect()
}

struct TargetResolver<'a> {
    ctx: &'a AppContext,
    manifest: &'a Location,
    platforms: &'a [Platform],
    kind: TargetType,
    reuse: &'a LockfileReuse,
    this_run: &'a FetchedThisRun,
    rows: TargetRows<'a>,
}

impl TargetResolver<'_> {
    async fn resolve_addons<'e>(
        &self,
        entries: impl IntoIterator<Item = (&'e Spanned<Addon>, &'e RelativePath)>,
        locked: &[LockedAddon],
    ) -> Vec<EntryResolution<AddonSource>> {
        stream::iter(entries)
            .map(|(addon, path)| self.resolve_addon_entry(addon, path, locked))
            .buffered(CONCURRENCY)
            .collect()
            .await
    }

    async fn resolve_addon_entry(
        &self,
        addon: &Spanned<Addon>,
        path: &RelativePath,
        locked: &[LockedAddon],
    ) -> EntryResolution<AddonSource> {
        let meta = PackageMeta::from(&addon.meta);
        let held =
            find_locked(locked, &addon.source, path).map(|held| with_meta(held.clone(), &meta));
        let label = EntryKind::Use.label(&addon.source);
        let resolve = async |task: &TaskHandle| -> Result<_, ProviderError> {
            let resolved = resolve_addon(
                self.ctx,
                self.manifest,
                &addon.source,
                self.platforms,
                path,
                self.this_run,
                task,
            )
            .await?;
            let size = total_size(&resolved);

            Ok((with_meta(lock(resolved, path.clone()), &meta), size))
        };

        let resolved = if addon.source.is_pinned_by_lockfile() {
            self.reuse
                .reuse_or_resolve(&self.rows, label, addon, held.as_ref(), resolve)
                .await
        } else {
            self.reuse
                .resolve_local(&self.rows, label, addon, held.as_ref(), resolve)
                .await
        };

        EntryResolution {
            name: addon.value.entry_name(),
            resolved,
            held,
        }
    }

    async fn resolve_includes(
        &self,
        includes: &[Spanned<Include>],
        locked: &[LockedInclude],
    ) -> Vec<EntryResolution<Include>> {
        let root = RelativePath::root();

        stream::iter(includes)
            .then(async |include| {
                let held = find_locked(locked, &include.value, &root);
                let resolve = async |task: &TaskHandle| -> Result<_, ProviderError> {
                    let side = self.kind.side();
                    let resolved = resolve_include(
                        self.ctx,
                        self.manifest,
                        &include.value,
                        side,
                        self.this_run,
                        task,
                    )
                    .await?;
                    let size = total_size(&resolved);

                    Ok((lock(resolved, root.clone()), size))
                };

                let label = include.value.label();
                let resolved = self
                    .reuse
                    .reuse_or_resolve(&self.rows, label, include, held, resolve)
                    .await;

                EntryResolution {
                    name: include.value.entry_name(),
                    resolved,
                    held: held.cloned(),
                }
            })
            .collect()
            .await
    }

    async fn resolve_packages<'e>(
        &self,
        declared: impl IntoIterator<Item = (&'e Spanned<Package>, &'e RelativePath)>,
        locked: &[LockedPackage],
    ) -> Vec<EntryResolution<DeclaredPackage>> {
        stream::iter(declared)
            .map(async |(declaration, path)| {
                let meta = PackageMeta::from(&declaration.meta);
                let (resolved, held) = self.resolve_package_entry(declaration, path, locked).await;

                EntryResolution {
                    name: declaration.value.entry_name(),
                    resolved: resolved.map(|locked| with_meta(locked, &meta)),
                    held: held.map(|locked| with_meta(locked, &meta)),
                }
            })
            .buffered(CONCURRENCY)
            .collect()
            .await
    }

    async fn resolve_package_entry(
        &self,
        declaration: &Spanned<Package>,
        path: &RelativePath,
        locked: &[LockedPackage],
    ) -> (Result<LockedPackage, ResolveError>, Option<LockedPackage>) {
        let requested = DeclaredPackage {
            name: declaration.name.clone(),
            declaration_hash: declaration.content_hash(),
        };
        let held = find_locked(locked, &requested, path);
        let label = EntryKind::Package.label(&declaration.name);
        let reread = held
            .filter(|_| declaration.reads_local_files() && self.reuse.reuses(&declaration.name));

        if let Some(held) = reread {
            let resolve = async |task: &TaskHandle| -> Result<_, ResolveError> {
                Ok((self.reread_package(declaration, held, task).await?, None))
            };

            let resolved = self
                .reuse
                .resolve_local(&self.rows, label, declaration, Some(held), resolve)
                .await;

            return (resolved, Some(held.clone()));
        }

        let resolve = async |task: &TaskHandle| -> Result<_, ResolveError> {
            let package = resolve_package(
                self.ctx,
                self.manifest,
                declaration,
                self.platforms,
                path,
                self.this_run,
                task,
            )
            .await?;

            Ok((lock(Resolved::new(requested, package), path.clone()), None))
        };

        let resolved = self
            .reuse
            .reuse_or_resolve(&self.rows, label, declaration, held, resolve)
            .await;

        (resolved, held.cloned())
    }

    async fn reread_package(
        &self,
        declaration: &Spanned<Package>,
        held: &LockedPackage,
        task: &TaskHandle,
    ) -> Result<LockedPackage, ResolveError> {
        let mut packages = Vec::with_capacity(held.packages.len());

        for package in &held.packages {
            let inputs = reread_local_inputs(
                self.ctx,
                self.manifest,
                declaration,
                package,
                self.platforms,
                self.this_run,
                task,
            )
            .await?;
            let recipe = match inputs != package.inputs && self.reuse.resolves() {
                true => recipe_of(self.ctx, declaration, &inputs).await?,
                false => package.recipe.clone(),
            };
            packages.push(ResolvedPackage {
                inputs,
                recipe,
                meta: package.meta.clone(),
            });
        }

        Ok(Locked {
            resolved: held.resolved.clone(),
            directory: held.directory.clone(),
            packages,
        })
    }
}

fn total_size<D>(resolved: &Resolved<D>) -> Option<Amount> {
    let total: u64 = resolved
        .packages
        .iter()
        .flat_map(ResolvedPackage::downloads)
        .filter_map(|download| download.size)
        .sum();

    (total > 0).then_some(Amount::Bytes(total))
}

pub(crate) fn find_locked<'a, D: Satisfies>(
    entries: &'a [Locked<D>],
    requested: &D,
    directory: &RelativePath,
) -> Option<&'a Locked<D>> {
    entries
        .iter()
        .find(|entry| entry.directory == *directory && entry.resolved.satisfies(requested))
}

fn with_meta<D>(locked: Locked<D>, meta: &PackageMeta) -> Locked<D> {
    Locked {
        packages: locked
            .packages
            .into_iter()
            .map(|package| ResolvedPackage {
                meta: meta.clone(),
                ..package
            })
            .collect(),
        ..locked
    }
}

fn lock<D>(resolved: Resolved<D>, directory: RelativePath) -> Locked<D> {
    Locked {
        resolved: resolved.resolved,
        directory,
        packages: resolved.packages,
    }
}
