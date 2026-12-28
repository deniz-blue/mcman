use mcman_io::relative_path::RelativePath;
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, AddonSource},
    lockfile::{DeclaredPackage, Locked, LockedPackage},
    manifest::{EntryKind, Include, IncludedFrom, IncludedPack, Package},
    platform::Platform,
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use miette::SourceSpan;

use crate::{
    diff::AddonState,
    resolve::{
        addon::{ResolveAddon, ResolveContext},
        include::resolve_include,
        jobs::Job,
        reuse::{resolve_again, EntryName, Found, IntoResolveError},
        targets::Runner,
        ProviderError, ResolveError, Resolved,
    },
};

/// one declared addon, include or package, resolved once for all the targets that declare it alike
pub(super) trait DeclaredEntry: PartialEq {
    type Resolved: Clone + PartialEq;
    type Error: IntoResolveError;

    fn name(&self) -> String;
    fn label(&self) -> String;
    fn span(&self) -> SourceSpan;
    /// read again every time, and held to the lockfile when only the lockfile may be used
    fn reads_local_files(&self) -> bool;
    fn platforms(&self) -> &[Platform];
    fn folder(&self) -> &RelativePath;
    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<Found<Locked<Self::Resolved>>, Self::Error>;
}

impl Runner<'_> {
    pub async fn entry<K: DeclaredEntry>(
        &self,
        job: &Job<K>,
    ) -> Result<Locked<K::Resolved>, ResolveError> {
        let key = &job.key;
        let task = self.rows.row(key.name(), &job.targets);
        let resolve = async |task: &TaskHandle| {
            let context = ResolveContext {
                app: self.app,
                manifest: self.manifest,
                platforms: key.platforms(),
                folder: key.folder(),
                this_run: self.this_run,
                parent: task,
            };

            key.resolve(&context).await
        };

        if key.reads_local_files() {
            resolve_again(task, key.label(), key.span(), resolve).await
        } else {
            self.reuse
                .resolve_new(task, key.label(), key.span(), resolve)
                .await
        }
    }
}

pub(super) struct AddonKey<'a> {
    pub declared: &'a Spanned<Addon>,
    pub platforms: Vec<Platform>,
    pub folder: &'a RelativePath,
}

impl PartialEq for AddonKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.declared.value.source == other.declared.value.source
            && self.platforms == other.platforms
            && self.folder == other.folder
    }
}

impl DeclaredEntry for AddonKey<'_> {
    type Resolved = AddonSource;
    type Error = ProviderError;

    fn name(&self) -> String {
        self.declared.value.entry_name()
    }

    fn label(&self) -> String {
        EntryKind::Use.label(&self.declared.source)
    }

    fn span(&self) -> SourceSpan {
        self.declared.span
    }

    fn reads_local_files(&self) -> bool {
        !self.declared.source.is_pinned_by_lockfile()
    }

    fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    fn folder(&self) -> &RelativePath {
        self.folder
    }

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<Found<Locked<AddonSource>>, ProviderError> {
        let resolved = self.declared.source.resolve(context).await?;
        let version = resolved.version_number.clone().or_else(|| {
            AddonState::version_of(&resolved.resolved, self.folder, &resolved.packages)
        });
        let name = self.name();
        let row = match version {
            Some(version) => format!("{name} {version}"),
            None => name,
        };

        Ok(Found {
            size: resolved.download_size(),
            resolved: resolved.locked_in(self.folder),
            row,
        })
    }
}

pub(super) struct IncludeKey<'a> {
    pub declared: &'a Spanned<Include>,
    pub side: Side,
    pub platforms: Vec<Platform>,
    pub locked_use: Option<AddonSource>,
    pub folder: &'a RelativePath,
}

impl PartialEq for IncludeKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.declared.value == other.declared.value
            && self.side == other.side
            && self.platforms == other.platforms
            && self.locked_use == other.locked_use
    }
}

impl DeclaredEntry for IncludeKey<'_> {
    type Resolved = Include;
    type Error = ProviderError;

    fn name(&self) -> String {
        self.declared.value.entry_name()
    }

    fn label(&self) -> String {
        self.declared.value.label()
    }

    fn span(&self) -> SourceSpan {
        self.declared.span
    }

    fn reads_local_files(&self) -> bool {
        false
    }

    fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    fn folder(&self) -> &RelativePath {
        self.folder
    }

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<Found<Locked<Include>>, ProviderError> {
        let declared = &self.declared.value;
        let include = match &self.locked_use {
            Some(source) => declared.kind().holding(IncludedPack {
                from: IncludedFrom::Use(Box::new(source.clone())),
                ..declared.pack().clone()
            }),
            None => declared.clone(),
        };
        let resolved = resolve_include(context, &include, self.side).await?;

        Ok(Found {
            size: resolved.download_size(),
            resolved: resolved.locked_in(self.folder),
            row: self.name(),
        })
    }
}

pub(super) struct PackageKey<'a> {
    pub declared: &'a Spanned<Package>,
    pub requested: DeclaredPackage,
    pub platforms: Vec<Platform>,
    pub folder: &'a RelativePath,
    pub reread: Option<LockedPackage>,
    pub recipe_may_change: bool,
}

impl PartialEq for PackageKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.requested == other.requested
            && self.platforms == other.platforms
            && self.folder == other.folder
            && self.reread == other.reread
    }
}

impl DeclaredEntry for PackageKey<'_> {
    type Resolved = DeclaredPackage;
    type Error = ResolveError;

    fn name(&self) -> String {
        self.declared.name.clone()
    }

    fn label(&self) -> String {
        EntryKind::Package.label(&self.declared.name)
    }

    fn span(&self) -> SourceSpan {
        self.declared.span
    }

    fn reads_local_files(&self) -> bool {
        self.reread.is_some()
    }

    fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    fn folder(&self) -> &RelativePath {
        self.folder
    }

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<Found<LockedPackage>, ResolveError> {
        let resolved = match &self.reread {
            Some(held) => {
                context
                    .reread_package(self.declared, held, self.recipe_may_change)
                    .await?
            }
            None => {
                let package = context.resolve_package(self.declared).await?;

                Resolved::new(self.requested.clone(), package).locked_in(self.folder)
            }
        };

        Ok(Found {
            resolved,
            row: self.name(),
            size: None,
        })
    }
}
