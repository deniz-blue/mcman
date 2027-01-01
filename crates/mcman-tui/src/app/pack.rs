use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
    sync::Arc,
};

use mcman_edit::{Entry, EntryId, PackDocument, PackHeader};
use mcman_editing::{
    describe::{AddonInfo, DescriptionKey, Descriptions},
    lock::LockedVersions,
    lookup::{EntryKey, ProjectInfo, Projects},
    open::OpenPack,
    save::LockProblem,
};
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonKind, AddonSource},
    platform::{Platform, PlatformKind},
};
use mcman_ops::convert::pack_file::PackFile;

use crate::app::{Browsing, Disk};

pub(crate) enum Lookup {
    WithTheRows,
    OfTheOpened,
}

pub(crate) struct KnownPack {
    pub file: PackFile,
    pub document: Box<dyn PackDocument>,
    pub locked: LockedVersions,
    pub history: Vec<(Box<dyn PackDocument>, usize)>,
    pub entries: Vec<Entry>,
    pub header: PackHeader,
    pub problems: Vec<String>,
    pub top: Entry,
    pub projects: Projects,
    pub identified: HashMap<String, ModrinthAddon>,
    pub asked_to_identify: HashSet<String>,
    pub descriptions: Descriptions,
    pub lookups: HashMap<DescriptionKey, Lookup>,
    pub may_look_up_unasked: Box<dyn Fn(AddonKind) -> bool>,
    pub disk: Disk,
    pub reached_by_targets: RefCell<HashMap<EntryId, Rc<[EntryId]>>>,
    pub browsing: Option<Browsing>,
    pub added: Vec<AddonSource>,
    pub lock_problem: Option<LockProblem>,
}

impl KnownPack {
    pub(crate) fn unread(pack: OpenPack) -> Self {
        Self {
            top: pack.document.pack_entry(),
            header: pack.document.header(),
            file: pack.file,
            document: pack.document,
            locked: pack.locked,
            history: Vec::new(),
            entries: Vec::new(),
            problems: Vec::new(),
            projects: Projects::new(),
            identified: HashMap::new(),
            asked_to_identify: HashSet::new(),
            descriptions: Descriptions::new(),
            lookups: HashMap::new(),
            may_look_up_unasked: Box::new(|_| true),
            disk: Disk::default(),
            reached_by_targets: RefCell::default(),
            browsing: None,
            added: Vec::new(),
            lock_problem: None,
        }
    }

    pub(crate) fn read_header(&mut self) {
        self.header = self.document.header();
        if let Some(browsing) = &self.browsing {
            let minecraft = browsing.minecraft.clone().map(|version| Platform {
                version: Some(version),
                ..Platform::unpinned(PlatformKind::Minecraft)
            });
            self.header.platforms = minecraft.into_iter().collect();
            self.header.loaders = browsing.loader.iter().cloned().collect();
        }
    }

    pub(crate) fn file_path(&self) -> &Path {
        self.file.path()
    }

    pub(crate) fn root(&self) -> &Path {
        match self.file_path().parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    }

    pub(crate) fn info(&self, entry: &Entry) -> Option<&ProjectInfo> {
        self.projects.get(&EntryKey::of(entry)?)
    }

    pub(crate) fn problem_of(&self, entry: &Entry) -> Option<String> {
        let nothing_matches = || self.info(entry)?.why_no_version_matches.clone();

        entry.problem.clone().or_else(nothing_matches)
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

    pub(crate) fn header_of(&self, entry: Option<&Entry>) -> Arc<PackHeader> {
        self.header_for(entry.map(|entry| &entry.id))
    }

    pub(crate) fn header_for(&self, id: Option<&EntryId>) -> Arc<PackHeader> {
        id.and_then(|id| Entry::find(&self.entries, id)?.group_header.clone())
            .unwrap_or_else(|| Arc::new(self.header.clone()))
    }

    pub(crate) fn is_the_pack(&self, id: &EntryId) -> bool {
        self.top.id == *id
    }

    pub(crate) fn can_fold(&self, entry: &Entry) -> bool {
        entry.holds_entries() && !self.is_the_pack(&entry.id)
    }
}
