use mcman_edit::{
    kdl::{self, KdlPack},
    Edit, Entry, PackDocument, PackHeader, ProjectVersion,
};
use mcman_editing::{
    lock::locked_versions,
    lookup::{look_up, EntryKey, EntryVersions, VersionsByEntry},
};
use mcman_kdl_lsp::Document;
use mcman_resolve::context::AppContext;

pub struct PackEntries {
    pack: KdlPack,
    header: PackHeader,
    entries: Vec<Entry>,
    versions: VersionsByEntry,
}

impl PackEntries {
    pub fn read(document: &Document) -> Option<Self> {
        let manifest = document.path.clone()?;
        let pack = KdlPack::new(manifest.clone(), String::new(), document.text.to_string());
        let mut entries = pack.entries();

        if let Ok(locked) = locked_versions(&manifest) {
            locked.fill(&mut entries);
        }

        Some(Self {
            header: pack.header(),
            pack,
            entries,
            versions: VersionsByEntry::new(),
        })
    }

    pub async fn look_up(context: &AppContext, document: &Document) -> Option<Self> {
        Self::read(document)?.with_published_versions(context).await
    }

    pub async fn with_published_versions(mut self, context: &AppContext) -> Option<Self> {
        self.versions = look_up(context, &self.header, &self.entries).await.ok()?;

        Some(self)
    }

    pub fn header(&self) -> &PackHeader {
        &self.header
    }

    pub fn pack(&self) -> &KdlPack {
        &self.pack
    }

    pub fn at(&self, offset: usize) -> Option<&Entry> {
        Entry::find(&self.entries, &self.pack.entry_at(offset)?)
    }

    pub fn all(&self) -> Vec<&Entry> {
        Entry::walk(&self.entries).collect()
    }

    pub fn versions_of(&self, entry: &Entry) -> Option<&EntryVersions> {
        self.versions.get(&EntryKey::of(entry, &self.header)?)
    }

    pub fn update_for(&self, entry: &Entry) -> Option<&ProjectVersion> {
        self.versions_of(entry)?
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
