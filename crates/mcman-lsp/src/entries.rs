use std::path::PathBuf;

use kdl_language_server::Document;
use mcman_edit::{kdl::KdlPack, Edit, Entry, PackDocument, PackHeader, Release};
use mcman_ops::{
    context::AppContext,
    editing::{locked_versions, look_up, EntryKey, ProjectInfo, Projects},
};

pub struct PackEntries {
    pub manifest: PathBuf,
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
            manifest,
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
        let mut found = Vec::new();
        let mut waiting: Vec<&Entry> = self.entries.iter().rev().collect();

        while let Some(entry) = waiting.pop() {
            waiting.extend(entry.children.iter().rev());
            found.push(entry);
        }

        found
    }

    pub fn info(&self, entry: &Entry) -> Option<&ProjectInfo> {
        self.projects.get(&EntryKey::of(entry)?)
    }

    pub fn update_for(&self, entry: &Entry) -> Option<&Release> {
        self.info(entry)?
            .update_for(entry)
            .filter(|_| entry.actions.update)
    }

    pub fn edited(&self, edits: impl IntoIterator<Item = Edit>) -> Option<String> {
        let mut pack = self.pack.clone();

        for edit in edits {
            pack.apply(&edit).ok()?;
        }

        Some(pack.text().to_owned()).filter(|text| text != self.pack.text())
    }
}
