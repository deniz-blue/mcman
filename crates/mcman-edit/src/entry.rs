use std::{path::PathBuf, sync::Arc};

use mcman_io::relative_path::RelativePath;
use mcman_kdl::AllowedValue;
use mcman_model::{
    addons::{
        channel::Channel, download::DownloadAddon, modrinth::ModrinthAddon,
        version_request::VersionRequest, Addon, AddonKind, AddonMeta, AddonSource,
    },
    manifest::PackFormat,
    platform::PlatformKind,
};
use mcman_types::Side;

use crate::PackHeader;

pub(crate) fn modrinth_source(project: &str, version: Option<String>) -> AddonSource {
    AddonSource::Modrinth(ModrinthAddon {
        id: project.to_owned(),
        version,
        channel: None,
        loader: None,
        files: Vec::new(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryId(pub String);

impl EntryId {
    pub fn of_the_pack() -> Self {
        Self("/pack".to_owned())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Pack,
    Platform,
    Target,
    Meta,
    Build,
    Execute,
    Select,
    Unknown,
    Directory,
    Group,
    Package,
    Addon,
    CopiedFolder,
    Include,
    Exclude,
    File,
    OnDiskFolder,
    OnDiskFile,
}

impl EntryKind {
    pub fn holds_entries(self) -> bool {
        matches!(
            self,
            Self::Pack
                | Self::Build
                | Self::Directory
                | Self::Group
                | Self::Package
                | Self::CopiedFolder
                | Self::OnDiskFolder
        )
    }

    pub fn is_on_disk(self) -> bool {
        matches!(self, Self::OnDiskFolder | Self::OnDiskFile)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntrySource {
    Addon(AddonKind),
    Include(PackFormat),
}

impl EntrySource {
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Addon(kind) => kind.type_name(),
            Self::Include(kind) => kind.type_name(),
        }
    }
}

pub fn entry_name(source: &AddonSource) -> String {
    match source {
        AddonSource::Download(download) => DownloadAddon::file_name_of(&download.url)
            .map_or_else(|| download.url.clone(), |name| name.to_string()),
        _ => match source.local_path() {
            None => source.name(),
            Some(path) if path.as_os_str().is_empty() => String::new(),
            Some(path) => path_clean::clean(path).display().to_string(),
        },
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inheritable<T> {
    pub own: Option<T>,
    pub inherited: Option<T>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub remove: bool,
    pub relocate: bool,
    pub set_side: bool,
    pub update: bool,
    pub pin: bool,
}

impl Actions {
    pub const NONE: Actions = Actions {
        remove: false,
        relocate: false,
        set_side: false,
        update: false,
        pin: false,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Number,
    YesOrNo,
    Choice(Vec<AllowedValue>),
    PlatformVersion(PlatformKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryField {
    pub name: String,
    pub value: Option<String>,
    pub default: Option<String>,
    pub kind: FieldKind,
    pub required: bool,
    pub is_argument: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModrinthRef {
    pub project: String,
    pub version_id: Option<String>,
    pub sha512: Option<String>,
    pub loader: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnDisk {
    pub path: PathBuf,
    pub size: Option<u64>,
    pub problem: Option<String>,
}

impl OnDisk {
    pub fn at(path: PathBuf) -> Self {
        Self {
            path,
            size: None,
            problem: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    pub kind: EntryKind,
    pub name: String,
    pub version: Option<String>,
    pub pinned: bool,
    pub is_disabled: bool,
    pub follows_latest: bool,
    pub source: Option<EntrySource>,
    pub addon: Option<AddonSource>,
    pub is_missing_its_name: bool,
    pub problem: Option<String>,
    pub side: Inheritable<Side>,
    pub overwrite: Inheritable<bool>,
    pub modrinth: Option<ModrinthRef>,
    pub folder: String,
    pub details: Vec<(&'static str, String)>,
    pub on_disk: Option<OnDisk>,
    pub version_field: Option<&'static str>,
    pub fields: Vec<EntryField>,
    pub actions: Actions,
    pub node: &'static str,
    pub takes: Vec<&'static str>,
    pub header_here: Option<Arc<PackHeader>>,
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
            is_disabled: false,
            follows_latest: false,
            source: None,
            addon: None,
            is_missing_its_name: false,
            problem: None,
            side: Inheritable::default(),
            overwrite: Inheritable::default(),
            modrinth: None,
            folder: String::new(),
            details: Vec::new(),
            on_disk: None,
            version_field: None,
            fields: Vec::new(),
            actions: Actions::NONE,
            node: "",
            takes: Vec::new(),
            header_here: None,
            children: Vec::new(),
        }
    }

    pub fn channel(&self) -> Option<Channel> {
        self.addon.as_ref().and_then(AddonSource::channel)
    }

    pub fn version_request(&self) -> VersionRequest<'_> {
        VersionRequest::of(self.version.as_deref(), self.channel())
    }

    pub fn walk(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
        let mut waiting: Vec<&Entry> = entries.iter().rev().collect();

        std::iter::from_fn(move || {
            let entry = waiting.pop()?;
            waiting.extend(entry.children.iter().rev());

            Some(entry)
        })
    }

    pub(crate) fn modrinth_addon_on(&self, side: Option<Side>) -> Option<Addon> {
        let source = self
            .addon
            .clone()
            .filter(|source| source.kind() == AddonKind::Modrinth)?;
        let meta = AddonMeta {
            side,
            ..AddonMeta::default()
        };

        Some(Addon { source, meta })
    }

    pub fn field(&self, name: &str) -> Option<&EntryField> {
        self.fields.iter().find(|field| field.name == name)
    }

    pub fn holds_entries(&self) -> bool {
        self.kind.holds_entries() || !self.children.is_empty()
    }

    pub fn addon_kind(&self) -> Option<AddonKind> {
        match self.source {
            Some(EntrySource::Addon(kind)) => Some(kind),
            _ => None,
        }
    }

    pub fn inner_folder(&self) -> String {
        if self.kind != EntryKind::Directory {
            return self.folder.clone();
        }
        let parsed = |folder: &str| RelativePath::parse(folder).unwrap_or_default();
        let joined = parsed(&self.folder).join(&parsed(&self.name));

        if joined.is_root() {
            String::new()
        } else {
            joined.to_string()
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
        Entry::walk(entries).find(|entry| entry.id == *id).cloned()
    }
}
