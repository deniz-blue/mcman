use std::{cell::RefCell, collections::HashMap, path::Path, rc::Rc, sync::Arc};

use mcman_edit::{Entry, EntryField, EntryId, FieldKind, PackDocument, PackHeader};
use mcman_editing::{lock::LockedVersions, open::OpenPack};
use mcman_model::{
    addons::AddonSource,
    platform::{Platform, PlatformKind},
};
use mcman_ops::convert::pack_file::PackFile;

use crate::app::{
    changes::problem_line, looked_up::LookedUp, yes_or_no, Browsing, Disk, OVERWRITE_PROPERTY,
};

pub(crate) struct KnownPack {
    pub file: PackFile,
    pub document: Box<dyn PackDocument>,
    pub locked: LockedVersions,
    pub history: Vec<(Box<dyn PackDocument>, usize)>,
    pub entries: Vec<Entry>,
    pub header: PackHeader,
    pub problems: Vec<String>,
    pub top: Entry,
    pub looked_up: LookedUp,
    pub added_while_searching: Vec<AddonSource>,
    pub disk: Disk,
    pub reached_by_targets: RefCell<HashMap<EntryId, Rc<[EntryId]>>>,
    pub browsing: Option<Browsing>,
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
            looked_up: LookedUp::default(),
            added_while_searching: Vec::new(),
            disk: Disk::default(),
            reached_by_targets: RefCell::default(),
            browsing: None,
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

    pub(crate) fn reread_problems(&mut self) {
        self.problems = self.document.manifest().map_or_else(Vec::new, |manifest| {
            let problems = manifest.problems();

            problems
                .iter()
                .map(|problem| problem_line(manifest, problem))
                .collect()
        });
        self.top.problem = self.problems.first().cloned();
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

    pub(crate) fn is_browsing(&self) -> bool {
        self.browsing.is_some()
    }

    pub(crate) fn differs_from(&self, before: &dyn PackDocument) -> bool {
        self.document.entries() != before.entries() || self.document.changes() != before.changes()
    }

    pub(crate) fn entry_by_id(&self, id: &EntryId) -> Option<Entry> {
        if self.is_the_pack(id) {
            Some(self.top.clone())
        } else {
            Entry::find(&self.entries, id).cloned()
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

    pub(crate) fn folders(&self) -> Vec<EntryId> {
        Entry::walk(&self.entries)
            .filter(|entry| self.can_fold(entry))
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn has_its_own_page(&self, entry: &Entry) -> bool {
        self.is_the_pack(&entry.id)
            || entry.is_an_addon()
            || !entry.is_on_disk() && self.document.manifest().is_some()
    }

    pub(crate) fn name_field(&self, entry: &Entry) -> Option<EntryField> {
        if entry.is_an_addon() {
            return None;
        }
        let mut fields = self.document.fields(&entry.id);
        let argument = fields
            .iter()
            .position(|field| field.is_argument && field.kind == FieldKind::Text);
        let position = argument.or_else(|| fields.iter().position(|field| field.name == "name"))?;

        Some(fields.swap_remove(position))
    }

    pub(crate) fn overwrite_field(&self, entry: &Entry) -> EntryField {
        let inherited = Entry::holder_of(&self.entries, &entry.id)
            .and_then(|holder| Entry::effective_overwrite(&self.entries, &holder));

        EntryField {
            name: OVERWRITE_PROPERTY.to_owned(),
            value: entry.meta.overwrite.map(|yes| yes_or_no(yes).to_owned()),
            default: Some(yes_or_no(inherited.unwrap_or(true)).to_owned()),
            kind: FieldKind::YesOrNo,
            required: false,
            is_argument: false,
        }
    }

    pub(crate) fn details_of(&self, entry: &Entry) -> Vec<(&'static str, String)> {
        let mut details = self.document.details(&entry.id);
        details.extend(self.locked.details(entry));

        details
    }

    pub(crate) fn updatable(&self) -> Vec<EntryId> {
        Entry::walk(&self.entries)
            .filter(|entry| self.document.actions(entry).update && self.update_for(entry).is_some())
            .map(|entry| entry.id.clone())
            .collect()
    }

    pub(crate) fn reached_by_target(&self, target: &EntryId) -> Rc<[EntryId]> {
        self.reached_by_targets
            .borrow_mut()
            .entry(target.clone())
            .or_insert_with(|| {
                let manifest = self.document.manifest();

                manifest
                    .map(|manifest| manifest.entries_in_target(target))
                    .unwrap_or_default()
                    .into()
            })
            .clone()
    }
}
