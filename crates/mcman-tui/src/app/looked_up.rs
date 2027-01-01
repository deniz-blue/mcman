use std::collections::{HashMap, HashSet};

use mcman_edit::{entry_name, Entry, EntryId, ReleaseFile};
use mcman_editing::{
    describe::{AddonInfo, DescriptionKey, Descriptions},
    lookup::{EntryKey, ProjectInfo, Projects},
};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonKind, AddonSource};

pub(crate) enum Lookup {
    WithTheRows,
    OfTheOpened,
}

pub(crate) struct LookedUp {
    pub projects: Projects,
    pub identified: HashMap<String, ModrinthAddon>,
    pub asked_to_identify: HashSet<String>,
    pub descriptions: Descriptions,
    pub lookups: HashMap<DescriptionKey, Lookup>,
    pub may_look_up_unasked: Box<dyn Fn(AddonKind) -> bool>,
}

impl Default for LookedUp {
    fn default() -> Self {
        Self {
            projects: Projects::new(),
            identified: HashMap::new(),
            asked_to_identify: HashSet::new(),
            descriptions: Descriptions::new(),
            lookups: HashMap::new(),
            may_look_up_unasked: Box::new(|_| true),
        }
    }
}

impl LookedUp {
    pub(crate) fn info(&self, entry: &Entry) -> Option<&ProjectInfo> {
        self.projects.get(&EntryKey::of(entry)?)
    }

    pub(crate) fn is_missing_any(&self, entries: &[Entry]) -> bool {
        Entry::walk(entries)
            .any(|entry| EntryKey::of(entry).is_some_and(|key| !self.projects.contains_key(&key)))
    }

    pub(crate) fn problem_of(&self, entry: &Entry) -> Option<String> {
        let nothing_matches = || self.info(entry)?.why_no_version_matches.clone();

        entry.problem.clone().or_else(nothing_matches)
    }

    pub(crate) fn newer(&self, entry: &Entry) -> Option<ReleaseFile> {
        let release = self.info(entry)?.newer.clone()?;

        (entry.version.as_deref() != Some(release.version_number.as_str())).then_some(release)
    }

    pub(crate) fn version_held(&self, entry: &Entry) -> Option<String> {
        let locked = || self.info(entry)?.version_number.clone();

        entry.version.clone().or_else(locked)
    }

    pub(crate) fn description(&self, entry: &Entry) -> Option<&AddonInfo> {
        let key = DescriptionKey::of(entry.addon()?);

        self.descriptions.get(&key)?.as_deref()
    }

    pub(crate) fn is_being_described(&self, entry: &Entry) -> bool {
        let Some(addon) = entry.addon() else {
            return false;
        };

        match self.lookups.get(&DescriptionKey::of(addon)) {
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

    pub(crate) fn is_in_the_pack(&self, entries: &[Entry], addon: &AddonSource) -> bool {
        match addon {
            AddonSource::Modrinth(modrinth) => Entry::walk(entries).any(|entry| {
                entry
                    .modrinth()
                    .is_some_and(|written| written.id == modrinth.id)
                    || self
                        .info(entry)
                        .is_some_and(|info| info.slug == modrinth.id)
            }),
            addon => Entry::has_addon(entries, addon.kind(), &entry_name(addon)),
        }
    }

    pub(crate) fn needed_by(&self, entries: &[Entry], entry: &Entry) -> Vec<String> {
        self.entries_needing(entries, entry)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    pub(crate) fn entries_needing(
        &self,
        entries: &[Entry],
        entry: &Entry,
    ) -> Vec<(EntryId, String)> {
        let mut needing: Vec<(EntryId, String)> = Vec::new();
        let Some(project) = self.info(entry).map(|info| &info.project_id) else {
            return needing;
        };

        for other in Entry::walk(entries) {
            let needs = self
                .info(other)
                .is_some_and(|info| info.requires.contains(project));
            if needs && !needing.iter().any(|(_, name)| *name == self.title(other)) {
                needing.push((other.id.clone(), self.title(other)));
            }
        }

        needing
    }
}
