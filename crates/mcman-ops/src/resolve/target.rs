use futures::{stream, StreamExt, TryFutureExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, PackageMeta},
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
        package::{reread_local_files, resolve_package},
        platform::resolve_platforms,
        reuse::TargetRows,
        FetchedThisRun, LockfileReuse, ProviderError, ResolveError, Resolved,
    },
};

pub async fn resolve_target(
    ctx: &AppContext,
    manifest: &Location,
    target: &FlatTarget,
    locked: Option<&LockedTarget>,
    reuse: &LockfileReuse,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<LockedTarget, ResolveError> {
    let rows = TargetRows {
        phase: parent,
        target: &target.target.name,
    };
    let held = locked.filter(|locked| locked.kind == target.target.kind);
    let held_platforms = held.map_or(&[][..], |held| held.platforms.as_slice());
    let platforms =
        resolve_platforms(ctx, &target.scope.platforms, held_platforms, reuse, &rows).await?;
    let empty = LockedTarget::default();
    let locked = held
        .filter(|held| held.platforms == platforms)
        .unwrap_or(&empty);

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
        .resolve_addons(target.scope.addons(), &locked.addons)
        .await?;
    let includes = resolver
        .resolve_includes(&target.scope.includes, &locked.includes)
        .await?;
    let packages = resolver
        .resolve_packages(target.scope.packages(), &locked.packages)
        .await?;

    Ok(LockedTarget {
        name: target.target.name.clone(),
        kind: target.target.kind,
        platforms,
        addons,
        includes,
        packages,
        meta: target.scope.meta.clone(),
    })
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
    ) -> Result<Vec<LockedAddon>, ResolveError> {
        stream::iter(entries)
            .map(|(addon, path)| self.resolve_addon_entry(addon, path, locked))
            .buffered(CONCURRENCY)
            .try_collect()
            .await
    }

    async fn resolve_addon_entry(
        &self,
        addon: &Spanned<Addon>,
        path: &RelativePath,
        locked: &[LockedAddon],
    ) -> Result<LockedAddon, ResolveError> {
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
                self.this_run,
                task,
            )
            .await?;
            let size = total_size(&resolved);

            Ok((with_meta(lock(resolved, path.clone()), &meta), size))
        };

        if addon.source.is_pinned_by_lockfile() {
            self.reuse
                .reuse_or_resolve(&self.rows, label, addon, held.as_ref(), resolve)
                .await
        } else {
            self.reuse
                .resolve_local(&self.rows, label, addon, held.as_ref(), resolve)
                .await
        }
    }

    async fn resolve_includes(
        &self,
        includes: &[Spanned<Include>],
        locked: &[LockedInclude],
    ) -> Result<Vec<LockedInclude>, ResolveError> {
        let root = RelativePath::root();

        stream::iter(includes)
            .then(|include| {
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

                self.reuse.reuse_or_resolve(
                    &self.rows,
                    include.value.label(),
                    include,
                    held,
                    resolve,
                )
            })
            .try_collect()
            .await
    }

    async fn resolve_packages<'e>(
        &self,
        declared: impl IntoIterator<Item = (&'e Spanned<Package>, &'e RelativePath)>,
        locked: &[LockedPackage],
    ) -> Result<Vec<LockedPackage>, ResolveError> {
        stream::iter(declared)
            .map(|(declaration, path)| {
                self.resolve_package_entry(declaration, path, locked)
                    .map_ok(|locked| with_meta(locked, &PackageMeta::from(&declaration.meta)))
            })
            .buffered(CONCURRENCY)
            .try_collect()
            .await
    }

    async fn resolve_package_entry(
        &self,
        declaration: &Spanned<Package>,
        path: &RelativePath,
        locked: &[LockedPackage],
    ) -> Result<LockedPackage, ResolveError> {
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

            return self
                .reuse
                .resolve_local(&self.rows, label, declaration, Some(held), resolve)
                .await;
        }

        let resolve = async |task: &TaskHandle| -> Result<_, ResolveError> {
            let package = resolve_package(
                self.ctx,
                self.manifest,
                declaration,
                self.platforms,
                self.this_run,
                task,
            )
            .await?;

            Ok((lock(Resolved::new(requested, package), path.clone()), None))
        };

        self.reuse
            .reuse_or_resolve(&self.rows, label, declaration, held, resolve)
            .await
    }

    async fn reread_package(
        &self,
        declaration: &Spanned<Package>,
        held: &LockedPackage,
        task: &TaskHandle,
    ) -> Result<LockedPackage, ResolveError> {
        let mut packages = Vec::with_capacity(held.packages.len());

        for package in &held.packages {
            packages.push(
                reread_local_files(
                    self.ctx,
                    self.manifest,
                    declaration,
                    package,
                    self.platforms,
                    self.this_run,
                    task,
                )
                .await?,
            );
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

fn find_locked<'a, D: Satisfies>(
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
