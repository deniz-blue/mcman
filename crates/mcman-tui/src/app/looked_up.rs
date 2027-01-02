use std::collections::{HashMap, HashSet};

use mcman_edit::{Entry, EntryId, ProjectVersion};
use mcman_editing::{
    describe::Descriptions,
    lookup::{EntryKey, EntryVersions, VersionsByEntry},
    providers::PublishedProject,
};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonKind, AddonSource};

use crate::app::pack::KnownPack;

pub(crate) enum Lookup {
    WithTheRows,
    OfTheOpened,
}

pub(crate) struct LookedUp {
    pub versions: VersionsByEntry,
    pub identified: HashMap<String, ModrinthAddon>,
    pub asked_to_identify: HashSet<String>,
    pub descriptions: Descriptions,
    pub lookups: HashMap<AddonSource, Lookup>,
    pub may_look_up_unasked: Box<dyn Fn(AddonKind) -> bool>,
}

impl Default for LookedUp {
    fn default() -> Self {
        Self {
            versions: VersionsByEntry::new(),
            identified: HashMap::new(),
            asked_to_identify: HashSet::new(),
            descriptions: Descriptions::new(),
            lookups: HashMap::new(),
            may_look_up_unasked: Box::new(|_| true),
        }
    }
}

impl LookedUp {
    pub(crate) fn description(&self, entry: &Entry) -> Option<&PublishedProject> {
        let project = entry.addon()?.project_only();

        self.descriptions.get(&project)?.as_deref()
    }

    pub(crate) fn is_being_described(&self, entry: &Entry) -> bool {
        let Some(addon) = entry.addon() else {
            return false;
        };

        match self.lookups.get(&addon.project_only()) {
            Some(Lookup::OfTheOpened) => true,
            Some(Lookup::WithTheRows) => (self.may_look_up_unasked)(addon.kind()),
            None => false,
        }
    }

    pub(crate) fn title(&self, entry: &Entry) -> String {
        match self.description(entry) {
            Some(description) => description.title.clone(),
            None => entry.name.clone(),
        }
    }
}

impl KnownPack {
    pub(crate) fn versions_of(&self, entry: &Entry) -> Option<&EntryVersions> {
        self.looked_up
            .versions
            .get(&EntryKey::of(entry, &self.header)?)
    }

    pub(crate) fn is_missing_versions(&self) -> bool {
        Entry::walk(&self.entries).any(|entry| {
            EntryKey::of(entry, &self.header)
                .is_some_and(|key| !self.looked_up.versions.contains_key(&key))
        })
    }

    pub(crate) fn problem_of(&self, entry: &Entry) -> Option<String> {
        let none_fits = || self.versions_of(entry)?.why_none_fits().map(str::to_owned);

        entry.problem.clone().or_else(none_fits)
    }

    pub(crate) fn update_for(&self, entry: &Entry) -> Option<&ProjectVersion> {
        self.versions_of(entry)?.update_for(entry)
    }

    pub(crate) fn version_held(&self, entry: &Entry) -> Option<String> {
        let locked = || {
            entry.modrinth_version_id()?;

            self.versions_of(entry)?.number().map(str::to_owned)
        };

        entry.version.clone().or_else(locked)
    }

    pub(crate) fn is_in_the_pack(&self, addon: &AddonSource) -> bool {
        match addon {
            AddonSource::Modrinth(modrinth) => Entry::walk(&self.entries).any(|entry| {
                entry
                    .modrinth()
                    .is_some_and(|written| written.id == modrinth.id)
                    || self
                        .versions_of(entry)
                        .is_some_and(|found| found.project.slug == modrinth.id)
            }),
            addon => Entry::has_addon(&self.entries, addon),
        }
    }

    pub(crate) fn needed_by(&self, entry: &Entry) -> Vec<String> {
        self.entries_needing(entry)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    pub(crate) fn entries_needing(&self, entry: &Entry) -> Vec<(EntryId, String)> {
        let mut needing: Vec<(EntryId, String)> = Vec::new();
        let Some(project) = self.versions_of(entry).map(|found| &found.project.id) else {
            return needing;
        };

        for other in Entry::walk(&self.entries) {
            let needs = self
                .versions_of(other)
                .is_some_and(|found| found.requires().any(|id| id == project.as_str()));
            if !needs {
                continue;
            }
            let title = self.looked_up.title(other);
            if !needing.iter().any(|(_, name)| *name == title) {
                needing.push((other.id.clone(), title));
            }
        }

        needing
    }
}
