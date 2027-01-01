use mcman_kdl::Spanned;
use mcman_model::{
    addons::Addon,
    lockfile::Entry,
    manifest::{EntryNodeKind, Include, Package},
    platform::Platform,
};
use mcman_output::{Amount, TaskHandle};
use miette::SourceSpan;

use crate::{
    addon::{ResolveAddon, ResolveContext},
    downloads::version_label,
    error::{ProviderError, ResolveError},
    include::resolve_include,
    jobs::SharedEntry,
    reuse::{resolve_again, EntryName, IntoResolveError, NewlyResolved},
    targets::ResolveRun,
};

pub(super) trait ResolvableEntry: PartialEq {
    type Error: IntoResolveError;

    fn name(&self) -> String;
    fn label(&self) -> String;
    fn span(&self) -> SourceSpan;
    fn reads_local_files(&self) -> bool;
    fn platforms(&self) -> &[Platform];
    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<Entry>, Self::Error>;
}

impl ResolveRun<'_> {
    pub(super) async fn resolve_shared<K: ResolvableEntry>(
        &self,
        shared_entry: &SharedEntry<K>,
    ) -> Result<Entry, ResolveError> {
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

fn size_of(entry: &Entry) -> Option<Amount> {
    let total = entry.download_size();

    (total > 0).then_some(Amount::Bytes(total))
}

pub struct AddonKey<'a> {
    pub declared: &'a Spanned<Addon>,
    pub key: String,
    pub platforms: Vec<Platform>,
}

impl PartialEq for AddonKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl ResolvableEntry for AddonKey<'_> {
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
    ) -> Result<NewlyResolved<Entry>, ProviderError> {
        let resolved = self.declared.source.resolve(context).await?;
        let version = resolved.version_number.or_else(|| {
            let exact = resolved.entry.addon.as_ref()?;

            version_label(exact, &resolved.entry)
        });
        let name = self.name();
        let shown_as = match version {
            Some(version) => format!("{name} {version}"),
            None => name,
        };

        Ok(NewlyResolved {
            size: size_of(&resolved.entry),
            resolved: resolved.entry,
            shown_as,
        })
    }
}

pub struct IncludeKey<'a> {
    pub declared: &'a Spanned<Include>,
    pub key: String,
    pub platforms: Vec<Platform>,
    pub held: Option<Entry>,
    pub rereads: bool,
}

impl PartialEq for IncludeKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.declared.pack().excludes == other.declared.pack().excludes
    }
}

impl ResolvableEntry for IncludeKey<'_> {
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
        self.rereads
    }

    fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<Entry>, ProviderError> {
        let held = self.held.as_ref();
        let entry = resolve_include(context, &self.declared.value, held).await?;

        Ok(NewlyResolved {
            size: size_of(&entry).filter(|_| held != Some(&entry)),
            resolved: entry,
            shown_as: self.name(),
        })
    }
}

pub struct PackageKey<'a> {
    pub declared: &'a Spanned<Package>,
    pub key: String,
    pub platforms: Vec<Platform>,
    pub held_inputs: Vec<Option<Entry>>,
    pub is_written: bool,
    pub may_look_up: bool,
}

impl PartialEq for PackageKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl ResolvableEntry for PackageKey<'_> {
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
        self.declared.reads_local_files()
    }

    fn platforms(&self) -> &[Platform] {
        &self.platforms
    }

    async fn resolve(
        &self,
        context: &ResolveContext<'_>,
    ) -> Result<NewlyResolved<Entry>, ResolveError> {
        if !self.may_look_up && !self.is_written {
            return Err(ResolveError::not_locked(&self.label(), self.span()));
        }
        let entry = context
            .resolve_package(self.declared, &self.held_inputs, self.may_look_up)
            .await?;

        Ok(NewlyResolved {
            resolved: entry,
            shown_as: self.name(),
            size: None,
        })
    }
}
