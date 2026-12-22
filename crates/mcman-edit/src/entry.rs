use mcman_types::Side;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryId(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    Group,
    Package,
    Addon,
    Include,
    File,
}

impl EntryKind {
    pub fn holds_entries(self) -> bool {
        matches!(self, Self::Directory | Self::Group | Self::Package)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub own: Option<Side>,
    pub inherited: Option<Side>,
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
    pub source: String,
    pub sides: Sides,
    pub overwrite: (Option<bool>, Option<bool>),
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
            source: String::new(),
            sides: Sides::default(),
            overwrite: (None, None),
            modrinth: None,
            folder: String::new(),
            details: Vec::new(),
            actions: Actions::NONE,
            children: Vec::new(),
        }
    }

    pub fn find(entries: &[Entry], id: &EntryId) -> Option<Entry> {
        entries.iter().find_map(|entry| match entry.id == *id {
            true => Some(entry.clone()),
            false => Entry::find(&entry.children, id),
        })
    }
}
