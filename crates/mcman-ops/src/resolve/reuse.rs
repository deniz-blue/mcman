use std::sync::atomic::{AtomicUsize, Ordering};

use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, AddonSource},
    flat::{FlatManifest, FlatTarget},
    manifest::{Include, Package},
    platform::Platform,
};
use mcman_output::{Amount, Outcome, TaskHandle};
use miette::{bail, Result, SourceSpan};

use crate::resolve::{ProviderError, ResolveError};

pub(super) struct TargetRows<'a> {
    pub phase: &'a TaskHandle,
    pub target: &'a str,
    pub reused_entries: &'a AtomicUsize,
}

impl TargetRows<'_> {
    pub fn row(&self, label: &str) -> TaskHandle {
        self.phase.task(format!("{}: {label}", self.target))
    }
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

    pub(super) async fn reuse_or_resolve<H: Clone, E: IntoResolveError>(
        &self,
        rows: &TargetRows<'_>,
        label: String,
        requested: &Spanned<impl EntryName>,
        held: Option<&H>,
        resolve: impl AsyncFnOnce(&TaskHandle) -> Result<(H, Option<Amount>), E>,
    ) -> Result<H, ResolveError> {
        let held = held.filter(|_| self.reuses(&requested.value.entry_name()));

        if let Some(held) = held {
            rows.reused_entries.fetch_add(1, Ordering::Relaxed);
            return Ok(held.clone());
        }
        let task = rows.row(&label);

        if !self.resolves() {
            return Err(ResolveError::not_locked(&label, requested.span));
        }

        let (resolved, size) = resolve(&task)
            .await
            .map_err(|error| error.into_resolve_error(&label, requested.span))?;
        task.finish(Outcome::Resolved, size);

        Ok(resolved)
    }

    pub(super) async fn resolve_local<H: PartialEq, E: IntoResolveError>(
        &self,
        rows: &TargetRows<'_>,
        label: String,
        requested: &Spanned<impl EntryName>,
        locked: Option<&H>,
        resolve: impl AsyncFnOnce(&TaskHandle) -> Result<(H, Option<Amount>), E>,
    ) -> Result<H, ResolveError> {
        let task = rows.row(&label);
        let (resolved, size) = resolve(&task)
            .await
            .map_err(|error| error.into_resolve_error(&label, requested.span))?;

        if !self.resolves() && locked != Some(&resolved) {
            return Err(ResolveError::not_locked(&label, requested.span));
        }
        task.finish(Outcome::Resolved, size);

        Ok(resolved)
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
            AddonSource::CurseForge(addon) => addon.project.clone(),
            AddonSource::GitHub(addon) => addon.repository.clone(),
            AddonSource::Maven(addon) => format!("{}:{}", addon.group, addon.artifact),
            AddonSource::Download(addon) => addon.path.file_name().unwrap_or(&addon.url).to_owned(),
            AddonSource::Jenkins(addon) => addon.job.clone(),
            AddonSource::File(addon) => addon.path.to_string(),
            AddonSource::Folder(addon) => addon.from.to_string_lossy().into_owned(),
            AddonSource::Git(addon) => addon.url.clone(),
            source @ (AddonSource::FabricLoader(_) | AddonSource::Spigot(_)) => {
                source.type_name().to_owned()
            }
        }
    }
}

impl EntryName for Include {
    fn entry_name(&self) -> String {
        self.location().to_string()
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
