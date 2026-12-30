use mcman_model::{
    addons::{Addon, AddonSource},
    flat::{FlatManifest, FlatTarget},
    manifest::{Include, IncludedFrom, Package},
    platform::Platform,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{bail, Result, SourceSpan};

use crate::resolve::error::{ProviderError, ResolveError};

pub(super) struct NewlyResolved<H> {
    pub resolved: H,
    pub shown_as: String,
    pub size: Option<Amount>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockfileReuse {
    Only,
    Prefer,
    Except(Vec<String>),
    Never,
}

impl LockfileReuse {
    pub fn reuses(&self, name: &str) -> bool {
        match self {
            Self::Only | Self::Prefer => true,
            Self::Except(names) => !names.iter().any(|excepted| excepted == name),
            Self::Never => false,
        }
    }

    pub fn resolves(&self) -> bool {
        !matches!(self, Self::Only)
    }

    pub(super) fn held<H: Clone>(&self, requested: &impl EntryName, held: Option<&H>) -> Option<H> {
        held.filter(|_| self.reuses(&requested.entry_name()))
            .cloned()
    }

    pub(super) async fn resolve_new<H, E: IntoResolveError>(
        &self,
        task: TaskHandle,
        label: String,
        at: SourceSpan,
        resolve: impl AsyncFnOnce(&TaskHandle) -> Result<NewlyResolved<H>, E>,
    ) -> Result<H, ResolveError> {
        if !self.resolves() {
            return Err(ResolveError::not_locked(&label, at));
        }

        resolve_again(task, label, at, resolve).await
    }

    pub(super) fn check_names(&self, flat: &FlatManifest) -> Result<()> {
        let Self::Except(names) = self else {
            return Ok(());
        };

        for name in names {
            if !flat
                .targets
                .iter()
                .any(|target| has_entry_named(target, name))
            {
                bail!("nothing in the manifest is named `{name}`");
            }
        }

        Ok(())
    }
}

pub(super) async fn resolve_again<H, E: IntoResolveError>(
    task: TaskHandle,
    label: String,
    at: SourceSpan,
    resolve: impl AsyncFnOnce(&TaskHandle) -> Result<NewlyResolved<H>, E>,
) -> Result<H, ResolveError> {
    let newly_resolved = resolve(&task)
        .await
        .map_err(|error| error.into_resolve_error(&label, at))?;
    task.rename(newly_resolved.shown_as);
    task.finish(Outcome::Resolved, newly_resolved.size);

    Ok(newly_resolved.resolved)
}

pub(super) trait IntoResolveError {
    fn into_resolve_error(self, declaration: &str, at: SourceSpan) -> ResolveError;
}

impl IntoResolveError for ProviderError {
    fn into_resolve_error(self, declaration: &str, at: SourceSpan) -> ResolveError {
        ResolveError::provider(&declaration, at, self)
    }
}

impl IntoResolveError for ResolveError {
    fn into_resolve_error(self, _: &str, _: SourceSpan) -> ResolveError {
        self
    }
}

pub(crate) trait EntryName {
    fn entry_name(&self) -> String;
}

impl EntryName for Platform {
    fn entry_name(&self) -> String {
        self.type_name().to_owned()
    }
}

impl EntryName for Addon {
    fn entry_name(&self) -> String {
        self.source.entry_name()
    }
}

impl EntryName for AddonSource {
    fn entry_name(&self) -> String {
        match self {
            AddonSource::Modrinth(addon) => addon.id.clone(),
            AddonSource::PaperMc(addon) => addon.project.clone(),
            AddonSource::Hangar(addon) => addon.project.clone(),
            AddonSource::Spigot(addon) => addon.resource.clone(),
            AddonSource::CurseForge(addon) => addon.project.clone(),
            AddonSource::GitHub(addon) => addon.repository.clone(),
            AddonSource::Maven(addon) => format!("{}:{}", addon.group, addon.artifact),
            AddonSource::Download(addon) => addon.path.file_name().unwrap_or(&addon.url).to_owned(),
            AddonSource::Jenkins(addon) => addon.job.clone(),
            AddonSource::File(addon) => addon.path.to_string(),
            AddonSource::Folder(addon) => addon.from.to_string_lossy().into_owned(),
            AddonSource::Git(addon) => addon.url.clone(),
            source @ (AddonSource::Fabric(_)
            | AddonSource::NeoForge(_)
            | AddonSource::Forge(_)
            | AddonSource::BuildTools(_)) => source.type_name().to_owned(),
        }
    }
}

impl EntryName for Include {
    fn entry_name(&self) -> String {
        match &self.pack().from {
            IncludedFrom::Location(location) => location.to_string(),
            IncludedFrom::Use(source) => source.entry_name(),
        }
    }
}

impl EntryName for Package {
    fn entry_name(&self) -> String {
        self.name.clone()
    }
}

pub(crate) fn has_entry_named(target: &FlatTarget, name: &str) -> bool {
    let scope = &target.scope;
    let platforms = scope
        .platforms
        .iter()
        .map(|platform| platform.value.entry_name());
    let includes = scope
        .includes
        .iter()
        .map(|include| include.value.entry_name());
    let addons = scope.addons().map(|(addon, _)| addon.value.entry_name());
    let packages = scope
        .packages()
        .map(|(package, _)| package.value.entry_name());

    platforms
        .chain(includes)
        .chain(addons)
        .chain(packages)
        .any(|entry| entry == name)
}
