use mcman_types::Side;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryId(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    Group,
    Package,
    Addon,
    CopiedFolder,
    Include,
    File,
    OnDiskFolder,
    OnDiskFile,
}

impl EntryKind {
    pub fn holds_entries(self) -> bool {
        matches!(
            self,
            Self::Directory | Self::Group | Self::Package | Self::CopiedFolder | Self::OnDiskFolder
        )
    }

    pub fn is_on_disk(self) -> bool {
        matches!(self, Self::OnDiskFolder | Self::OnDiskFile)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setting<T> {
    pub own: Option<T>,
    pub inherited: Option<T>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub remove: bool,
    pub relocate: bool,
    pub set_side: bool,
    pub update: bool,
}

impl Actions {
    pub const NONE: Actions = Actions {
        remove: false,
        relocate: false,
        set_side: false,
        update: false,
    };
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModrinthRef {
    pub project: String,
    pub version_id: Option<String>,
    pub sha512: Option<String>,
    pub loader: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    pub kind: EntryKind,
    pub name: String,
    pub version: Option<String>,
    pub pinned: bool,
    pub follows_newest: bool,
    pub source: String,
    pub side: Setting<Side>,
    pub overwrite: Setting<bool>,
    pub modrinth: Option<ModrinthRef>,
    pub folder: String,
    pub details: Vec<(&'static str, String)>,
    pub actions: Actions,
    pub children: Vec<Entry>,
}

impl Entry {
    pub fn new(id: EntryId, kind: EntryKind, name: impl Into<String>) -> Self {
        Self {
            id,
            kind,
            name: name.into(),
            version: None,
            pinned: false,
            follows_newest: false,
            source: String::new(),
            side: Setting::default(),
            overwrite: Setting::default(),
            modrinth: None,
            folder: String::new(),
            details: Vec::new(),
            actions: Actions::NONE,
            children: Vec::new(),
        }
    }

    pub fn inner_folder(&self) -> String {
        let name = self.name.trim_start_matches("./").trim_matches('/');

        match (self.kind, self.folder.as_str(), name) {
            (EntryKind::Directory, "", name) if name != "." => name.to_owned(),
            (EntryKind::Directory, folder, name) if !["", "."].contains(&name) => {
                format!("{folder}/{name}")
            }
            (_, folder, _) => folder.to_owned(),
        }
    }

    pub fn directories_installing_to<'a>(entries: &'a [Entry], folder: &str) -> Vec<&'a Entry> {
        let mut found = Vec::new();

        for entry in entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::Directory)
        {
            if entry.inner_folder() == folder {
                found.push(entry);
            }
            found.extend(Entry::directories_installing_to(&entry.children, folder));
        }

        found
    }

    pub fn find(entries: &[Entry], id: &EntryId) -> Option<Entry> {
        entries.iter().find_map(|entry| match entry.id == *id {
            true => Some(entry.clone()),
            false => Entry::find(&entry.children, id),
        })
    }
}
