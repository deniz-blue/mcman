use std::sync::Arc;

use mcman_edit::{
    kdl::{self, KdlPack},
    Edit, Entry, PackDocument, PackHeader, ReleaseFile,
};
use mcman_editing::{
    lock::locked_versions,
    lookup::{look_up, EntryKey, ProjectInfo, Projects},
};
use mcman_kdl_lsp::Document;
use mcman_resolve::context::AppContext;

pub struct PackEntries {
    pack: KdlPack,
    entries: Vec<Entry>,
    projects: Projects,
}

impl PackEntries {
    pub fn read(document: &Document) -> Option<Self> {
        let manifest = document.path.clone()?;
        let pack =
            KdlPack::parse(manifest.clone(), String::new(), document.text.to_string()).ok()?;
        let mut entries = pack.entries();

        if let Ok(locked) = locked_versions(&manifest) {
            locked.fill(&mut entries);
        }

        Some(Self {
            pack,
            entries,
            projects: Projects::new(),
        })
    }

    pub async fn look_up(context: &AppContext, document: &Document) -> Option<Self> {
        let mut read = Self::read(document)?;
        read.projects = look_up(context, &read.pack.header(), &read.entries)
            .await
            .ok()?;

        Some(read)
    }

    pub fn header(&self) -> PackHeader {
        self.pack.header()
    }

    pub fn pack(&self) -> &KdlPack {
        &self.pack
    }

    pub fn at(&self, offset: usize) -> Option<Entry> {
        Entry::find(&self.entries, &self.pack.entry_at(offset)?)
    }

    pub fn all(&self) -> Vec<&Entry> {
        Entry::walk(&self.entries).collect()
    }

    pub fn info(&self, entry: &Entry) -> Option<&ProjectInfo> {
        let header = Entry::header_above(&self.entries, &entry.id);

        self.projects
            .get(&EntryKey::of(entry, header.map(Arc::as_ref))?)
    }

    pub fn update_for(&self, entry: &Entry) -> Option<&ReleaseFile> {
        self.info(entry)?
            .update_for(entry)
            .filter(|_| kdl::actions(entry).update)
    }

    pub fn edited(&self, edits: impl IntoIterator<Item = Edit>) -> Option<String> {
        let mut pack = self.pack.clone();

        for edit in edits {
            pack.apply(&edit).ok()?;
        }

        Some(pack.text().to_owned()).filter(|text| text != self.pack.text())
    }
}
