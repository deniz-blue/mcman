use mcman_io::relative_path::RelativePath;
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, AddonSource},
    lockfile::{DeclaredPackage, Locked, LockedPackage},
    manifest::{EntryNodeKind, Include, Package},
    platform::Platform,
};
use mcman_output::TaskHandle;
use miette::SourceSpan;

use crate::{
    addon::{ResolveAddon, ResolveContext},
    downloads::version_label,
    error::{ProviderError, ResolveError},
    include::resolve_include,
    jobs::SharedEntry,
    locking::LockKey,
    reuse::{resolve_again, EntryName, IntoResolveError, NewlyResolved},
    targets::ResolveRun,
    Resolved,
};

pub(super) trait ResolvableEntry: PartialEq {
    type Resolved: Clone + PartialEq;
    type Error: IntoResolveError;

    fn name(&self) -> String;
    fn label(&self) -> String;
    fn span(&self) -> SourceSpan;
    fn reads_local_files(&self) -> bool;
    fn must_match_the_lockfile(&self) -> bool {
        false
    }
    fn platforms(&self) -> &[Platform];
    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<Locked<Self::Resolved>>, Self::Error>;
}

impl ResolveRun<'_> {
    pub(super) async fn resolve_shared<K: ResolvableEntry>(
        &self,
        shared_entry: &SharedEntry<K>,
    ) -> Result<Locked<K::Resolved>, ResolveError> {
        let key = &shared_entry.key;
        let task = self.entry_tasks.task_for(key.name(), &shared_entry.targets);
        let resolve = async |task: &TaskHandle| {
            let context = ResolveContext {
                app: self.app,
                manifest: self.manifest,
                platforms: key.platforms(),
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

pub struct AddonKey<'a> {
    pub declared: &'a Spanned<Addon>,
    pub key: String,
    pub platforms: Vec<Platform>,
    pub folder: &'a RelativePath,
}

impl PartialEq for AddonKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl ResolvableEntry for AddonKey<'_> {
    type Resolved = AddonSource;
    type Error = ProviderError;

    fn name(&self) -> String {
        self.declared.value.entry_name()
    }

    fn label(&self) -> String {
        EntryNodeKind::Use.label(&self.declared.source)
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

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<Locked<AddonSource>>, ProviderError> {
        let resolved = self.declared.source.resolve(context).await?;
        let version = resolved
            .version_number
            .clone()
            .or_else(|| version_label(&resolved.resolved, &resolved.packages));
        let name = self.name();
        let shown_as = match version {
            Some(version) => format!("{name} {version}"),
            None => name,
        };

        Ok(NewlyResolved {
            size: resolved.download_size(),
            resolved: resolved.locked_in(self.declared.source.line(), self.folder),
            shown_as,
        })
    }
}

pub struct IncludeKey<'a> {
    pub declared: &'a Spanned<Include>,
    pub key: String,
    pub platforms: Vec<Platform>,
    pub folder: &'a RelativePath,
}

impl PartialEq for IncludeKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl ResolvableEntry for IncludeKey<'_> {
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

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<Locked<Include>>, ProviderError> {
        let declared = &self.declared.value;
        let resolved = resolve_include(context, declared).await?;

        Ok(NewlyResolved {
            size: resolved.download_size(),
            resolved: resolved.locked_in(declared.line(), self.folder),
            shown_as: self.name(),
        })
    }
}

pub struct PackageKey<'a> {
    pub declared: &'a Spanned<Package>,
    pub key: String,
    pub requested: DeclaredPackage,
    pub platforms: Vec<Platform>,
    pub folder: &'a RelativePath,
    pub reread: Option<LockedPackage>,
    pub recipe_may_change: bool,
}

impl PartialEq for PackageKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.reread == other.reread
    }
}

impl ResolvableEntry for PackageKey<'_> {
    type Resolved = DeclaredPackage;
    type Error = ResolveError;

    fn name(&self) -> String {
        self.declared.name.clone()
    }

    fn label(&self) -> String {
        EntryNodeKind::Package.label(&self.declared.name)
    }

    fn span(&self) -> SourceSpan {
        self.declared.span
    }

    fn reads_local_files(&self) -> bool {
        self.reread.is_some()
    }

    fn must_match_the_lockfile(&self) -> bool {
        self.reads_local_files()
    }

    fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<LockedPackage>, ResolveError> {
        let resolved = if let Some(held) = &self.reread {
            context
                .reread_package(self.declared, held, self.recipe_may_change)
                .await?
        } else {
            let package = context.resolve_package(self.declared).await?;

            let line = self.declared.value.line();
            Resolved::new(self.requested.clone(), package).locked_in(line, self.folder)
        };

        Ok(NewlyResolved {
            resolved,
            shown_as: self.name(),
            size: None,
        })
    }
}
