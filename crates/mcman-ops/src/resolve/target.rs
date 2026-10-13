use futures::{stream, StreamExt, TryFutureExt, TryStreamExt};
use mcman_io::{location::Location, relative_path::RelativePath};
use mcman_kdl::Spanned;
use mcman_model::{
    addons::Addon,
    flat::FlatTarget,
    lockfile::{DeclaredPackage, Locked, LockedAddon, LockedInclude, LockedTarget},
    manifest::{EntryKind, Include, PackageDeclaration, TargetType},
    package::{Package, PackageContents},
    platform::Platform,
    satisfies::Satisfies,
};
use mcman_output::{Amount, TaskHandle};

use crate::{
    context::{AppContext, CONCURRENCY},
    resolve::{
        addon::resolve_addon, include::resolve_include, package::resolve_package,
        platform::resolve_platforms, CopiedLocations, LockfileReuse, ProviderError, ResolveError,
        Resolved,
    },
};

pub async fn resolve_target(
    ctx: &AppContext,
    manifest: &Location,
    target: &FlatTarget,
    locked: Option<&LockedTarget>,
    reuse: &LockfileReuse,
    copied: &CopiedLocations,
    parent: &TaskHandle,
) -> Result<LockedTarget, ResolveError> {
    let held = locked.filter(|locked| locked.kind == target.target.kind);
    let held_platforms = held.map_or(&[][..], |held| held.platforms.as_slice());
    let platforms =
        resolve_platforms(ctx, &target.scope.platforms, held_platforms, reuse, parent).await?;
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
        copied,
        parent,
    };

    let root = RelativePath::root();
    let runtimes = resolver
        .resolve_addons(
            EntryKind::Runtime,
            target.scope.runtimes.iter().map(|runtime| (runtime, &root)),
            &locked.runtimes,
        )
        .await?;
    let addons = resolver
        .resolve_addons(EntryKind::Use, target.scope.addons(), &locked.addons)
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
        runtimes,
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
    copied: &'a CopiedLocations,
    parent: &'a TaskHandle,
}

impl TargetResolver<'_> {
    async fn resolve_addons<'e>(
        &self,
        kind: EntryKind,
        entries: impl IntoIterator<Item = (&'e Spanned<Addon>, &'e RelativePath)>,
        locked: &[LockedAddon],
    ) -> Result<Vec<LockedAddon>, ResolveError> {
        stream::iter(entries)
            .map(|(addon, path)| {
                let held = find_locked(locked, &addon.source, path)
                    .filter(|_| addon.source.is_pinned_by_lockfile() || !self.reuse.resolves());
                let resolve = async move |task: &TaskHandle| -> Result<_, ProviderError> {
                    let resolved =
                        resolve_addon(self.ctx, self.manifest, &addon.source, self.platforms, task)
                            .await?;
                    let size = total_size(&resolved);

                    Ok((lock(resolved, path.clone()), size))
                };

                self.reuse
                    .reuse_or_resolve(self.parent, kind.label(&addon.source), addon, held, resolve)
                    .map_ok(|locked| Locked {
                        packages: locked
                            .packages
                            .into_iter()
                            .map(|package| Package {
                                meta: addon.meta.clone(),
                                ..package
                            })
                            .collect(),
                        ..locked
                    })
            })
            .buffered(CONCURRENCY)
            .try_collect()
            .await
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
                        self.copied,
                        task,
                    )
                    .await?;
                    let size = total_size(&resolved);

                    Ok((lock(resolved, root.clone()), size))
                };

                self.reuse.reuse_or_resolve(
                    self.parent,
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
        declared: impl IntoIterator<Item = (&'e Spanned<PackageDeclaration>, &'e RelativePath)>,
        locked: &[DeclaredPackage],
    ) -> Result<Vec<DeclaredPackage>, ResolveError> {
        stream::iter(declared)
            .map(|(declaration, path)| {
                let declaration_hash = declaration.content_hash();
                let held = locked.iter().find(|held| {
                    held.name == declaration.name
                        && held.directory == *path
                        && held.declaration_hash == declaration_hash
                });
                let resolve = async move |task: &TaskHandle| -> Result<_, ResolveError> {
                    let package =
                        resolve_package(self.ctx, self.manifest, declaration, self.platforms, task)
                            .await?;
                    let declared = DeclaredPackage {
                        name: declaration.name.clone(),
                        declaration_hash,
                        directory: path.clone(),
                        package,
                    };

                    Ok((declared, None))
                };

                self.reuse
                    .reuse_or_resolve(
                        self.parent,
                        EntryKind::Package.label(&declaration.name),
                        declaration,
                        held,
                        resolve,
                    )
                    .map_ok(|declared| DeclaredPackage {
                        package: Package {
                            meta: declaration.meta.clone(),
                            ..declared.package
                        },
                        ..declared
                    })
            })
            .buffered(CONCURRENCY)
            .try_collect()
            .await
    }
}

fn total_size<D>(resolved: &Resolved<D>) -> Option<Amount> {
    let total: u64 = resolved
        .packages
        .iter()
        .flat_map(|package| match &package.contents {
            PackageContents::Downloads(downloads) => downloads.as_slice(),
            PackageContents::Built(_)
            | PackageContents::Extracted(_)
            | PackageContents::Local(_) => &[],
        })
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

fn lock<D>(resolved: Resolved<D>, directory: RelativePath) -> Locked<D> {
    Locked {
        resolved: resolved.resolved,
        directory,
        packages: resolved.packages,
    }
}
