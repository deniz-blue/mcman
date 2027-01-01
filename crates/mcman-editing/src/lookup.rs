use std::collections::{HashMap, HashSet};

use mcman_api::{
    modrinth::{ModrinthProject, ModrinthProjectId, ModrinthVersion},
    ApiError,
};
use mcman_edit::{Entry, PackHeader, ReleaseFile};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::modrinth::{looks_like_version_id, ModrinthAddon},
    satisfies::exact_version,
};
use mcman_resolve::{
    addon::{folder_on_platforms::FolderOnPlatforms, modrinth::ModrinthLookup},
    concurrency::join_at_most,
    context::{AppContext, CONCURRENCY},
    error::ProviderError,
    modrinth_updates::ModrinthUpdates,
};
use miette::{IntoDiagnostic, Result};

use crate::{additions::required_by, releases::release_of};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryKey {
    addon: ModrinthAddon,
    place: FolderOnPlatforms,
    follows_latest: bool,
}

impl EntryKey {
    pub fn of(entry: &Entry, pack: &PackHeader) -> Option<EntryKey> {
        let addon = entry.modrinth()?.clone();
        let header = entry.group_header.as_deref().unwrap_or(pack);

        Some(EntryKey {
            addon,
            place: FolderOnPlatforms {
                platforms: header.platforms.clone(),
                folder: RelativePath::parse(&entry.folder).unwrap_or_default(),
            },
            follows_latest: entry.follows_latest(),
        })
    }

    fn pin(&self) -> Option<&str> {
        exact_version(self.addon.version.as_deref())
    }
}

#[derive(Clone, Debug)]
pub struct EntryVersions {
    pub project: ModrinthProject,
    pub chosen: Result<ModrinthVersion, String>,
    pub newer: Option<ReleaseFile>,
}

impl EntryVersions {
    pub fn number(&self) -> Option<&str> {
        Some(&self.chosen.as_ref().ok()?.version_number)
    }

    pub fn why_none_fits(&self) -> Option<&str> {
        self.chosen.as_ref().err().map(String::as_str)
    }

    pub fn requires(&self) -> impl Iterator<Item = String> + '_ {
        self.chosen.iter().flat_map(required_by)
    }

    pub fn update_for(&self, entry: &Entry) -> Option<&ReleaseFile> {
        self.newer
            .as_ref()
            .filter(|release| entry.version.as_deref() != Some(release.version_number.as_str()))
    }
}

pub type VersionsByEntry = HashMap<EntryKey, EntryVersions>;

struct Choice<'a> {
    lookup: ModrinthLookup<'a>,
    version: ModrinthVersion,
}

impl<'a> Choice<'a> {
    async fn of(ctx: &'a AppContext, key: &'a EntryKey) -> Result<Self, ProviderError> {
        let lookup = ModrinthLookup::new(ctx, &key.addon, &key.place)?;
        let version = lookup.chosen_version().await?;

        Ok(Self { lookup, version })
    }

    async fn prefetch_update(&self, updates: &ModrinthUpdates, key: &EntryKey) {
        if key.pin().is_some() {
            updates
                .include_in_next_fetch(&self.lookup, &self.version, key.follows_latest)
                .await;
        }
    }

    async fn update(
        &self,
        updates: &ModrinthUpdates,
        key: &EntryKey,
    ) -> Result<Option<ReleaseFile>, ApiError> {
        if key.pin().is_none() {
            return Ok(None);
        }
        let newer = updates
            .newer_than(&self.lookup, &self.version, key.follows_latest)
            .await?;

        Ok(newer.as_ref().and_then(release_of))
    }
}

pub async fn look_up(
    ctx: &AppContext,
    header: &PackHeader,
    entries: &[Entry],
) -> Result<VersionsByEntry> {
    let keys: HashSet<EntryKey> = Entry::walk(entries)
        .filter_map(|entry| EntryKey::of(entry, header))
        .collect();
    let ids: Vec<ModrinthProjectId> = keys
        .iter()
        .map(|key| ModrinthProjectId(key.addon.id.clone()))
        .collect();
    let pinned_ids = keys
        .iter()
        .filter_map(EntryKey::pin)
        .filter(|pin| looks_like_version_id(pin))
        .map(str::to_owned)
        .collect();
    ctx.modrinth_versions
        .include_in_next_fetch(pinned_ids)
        .await;
    let projects = ctx
        .modrinth_projects
        .projects(&ctx.modrinth(), &ids)
        .await
        .into_diagnostic()?;

    let choices = join_at_most(CONCURRENCY, keys.iter().map(|key| Choice::of(ctx, key))).await;
    let updates = ModrinthUpdates::default();
    for (key, choice) in keys.iter().zip(&choices) {
        if let Ok(choice) = choice {
            choice.prefetch_update(&updates, key).await;
        }
    }

    let mut found = VersionsByEntry::new();
    for (key, choice) in keys.iter().zip(choices) {
        let Some(project) = project_named(&projects, &key.addon.id) else {
            continue;
        };
        let newer = match &choice {
            Ok(choice) => choice.update(&updates, key).await.into_diagnostic()?,
            Err(_) => None,
        };
        let chosen = match choice {
            Ok(choice) => Ok(choice.version),
            Err(ProviderError::Api(error)) => return Err(error).into_diagnostic(),
            Err(error) => Err(error.to_string()),
        };
        let versions = EntryVersions {
            project: project.clone(),
            chosen,
            newer,
        };
        found.insert(key.clone(), versions);
    }

    Ok(found)
}

fn project_named<'a>(projects: &'a [ModrinthProject], name: &str) -> Option<&'a ModrinthProject> {
    projects
        .iter()
        .find(|project| project.id.as_str() == name || project.slug == name)
}
