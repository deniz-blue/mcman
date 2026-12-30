use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use mcman_io::relative_path::RelativePath;
use mcman_kdl::{AllowedValue, KdlNamedNode};
use mcman_model::{
    addons::{
        channel::Channel,
        download::DownloadAddon,
        modrinth::{looks_like_version_id, ModrinthAddon},
        version_request::VersionRequest,
        Addon, AddonKind, AddonSource,
    },
    manifest::{
        Directory, Exclude, Group, Include, PackFormat, Package, PackageSelection, Target,
        TargetMeta,
    },
    package::build::{steps::execute::ExecuteStep, PackageBuild},
    platform::{Platform, PlatformKind},
    satisfies::exact_version,
};
use mcman_types::Side;

use crate::PackHeader;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EntryId(pub String);

impl EntryId {
    pub fn of_the_pack() -> Self {
        Self("/pack".to_owned())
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

impl EntryField {
    pub fn is_a_version(&self) -> bool {
        matches!(self.kind, FieldKind::PlatformVersion(_))
            || ["version", "build"].contains(&self.name.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    pub name: String,
    pub problem: Option<String>,
    pub side: Option<Side>,
    pub overwrite: Option<bool>,
    pub folder: String,
    pub row: Row,
    pub children: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Pack {
        version: Option<String>,
        fields: Vec<EntryField>,
        details: Vec<(&'static str, String)>,
    },
    Folder(Folder, Vec<EntryField>),
    Setting(Setting, Vec<EntryField>),
    Include(PackFormat, Vec<EntryField>),
    Addon(AddonRow),
    File(FileRow),
    OnDisk(OnDisk),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Folder {
    Directory,
    Group(Arc<PackHeader>),
    Package,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Platform,
    Target,
    Meta,
    Build,
    Execute,
    Select,
    Exclude,
    Unknown(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddonRow {
    pub listing: Listing,
    pub version: Version,
    pub is_disabled: bool,
    pub sha512: Option<String>,
    pub fields: Vec<EntryField>,
    pub details: Vec<(&'static str, String)>,
    pub listed_in: ListedIn,
    pub on_disk: Option<OnDisk>,
}

impl AddonRow {
    pub fn of(listing: Listing) -> Self {
        Self {
            listing,
            version: Version::Other(None),
            is_disabled: false,
            sha512: None,
            fields: Vec::new(),
            details: Vec::new(),
            listed_in: ListedIn::Pack,
            on_disk: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListedIn {
    #[default]
    Pack,
    Package,
    Include,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    Addon(AddonSource),
    Unnamed(AddonKind),
    Unreadable,
}

impl Listing {
    pub fn addon(&self) -> Option<&AddonSource> {
        match self {
            Self::Addon(addon) => Some(addon),
            Self::Unnamed(_) | Self::Unreadable => None,
        }
    }

    pub fn kind(&self) -> Option<AddonKind> {
        match self {
            Self::Addon(addon) => Some(addon.kind()),
            Self::Unnamed(kind) => Some(*kind),
            Self::Unreadable => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Version {
    Latest(Option<String>),
    Pinned(Option<String>),
    Other(Option<String>),
}

impl Version {
    pub fn with_number(self, number: String) -> Self {
        match self {
            Self::Latest(_) => Self::Latest(Some(number)),
            Self::Pinned(_) => Self::Pinned(Some(number)),
            Self::Other(_) => Self::Other(Some(number)),
        }
    }

    pub fn number(&self) -> Option<&str> {
        match self {
            Self::Latest(number) | Self::Pinned(number) | Self::Other(number) => number.as_deref(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileRow {
    pub version: Option<String>,
    pub is_disabled: bool,
    pub details: Vec<(&'static str, String)>,
    pub on_disk: Option<OnDisk>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnDisk {
    Folder(PathBuf),
    File {
        path: PathBuf,
        size: Option<Result<u64, String>>,
    },
}

impl OnDisk {
    pub fn path(&self) -> &Path {
        match self {
            Self::Folder(path) | Self::File { path, .. } => path,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub remove: bool,
    pub relocate: bool,
    pub set_side: bool,
    pub update: bool,
    pub pin: bool,
    pub version_field: Option<&'static str>,
}

impl Actions {
    pub const NONE: Actions = Actions {
        remove: false,
        relocate: false,
        set_side: false,
        update: false,
        pin: false,
        version_field: None,
    };
}

impl Entry {
    pub fn new(id: EntryId, name: impl Into<String>, row: Row) -> Self {
        Self {
            id,
            name: name.into(),
            problem: None,
            side: None,
            overwrite: None,
            folder: String::new(),
            row,
            children: Vec::new(),
        }
    }

    pub fn addon_row(&self) -> Option<&AddonRow> {
        match &self.row {
            Row::Addon(row) => Some(row),
            Row::Pack { .. }
            | Row::Folder(..)
            | Row::Setting(..)
            | Row::Include(..)
            | Row::File(_)
            | Row::OnDisk(_) => None,
        }
    }

    pub fn addon(&self) -> Option<&AddonSource> {
        self.addon_row()?.listing.addon()
    }

    pub fn is_an_addon(&self) -> bool {
        matches!(self.row, Row::Addon(_) | Row::File(_))
    }

    pub fn is_unnamed(&self) -> bool {
        self.addon_row()
            .is_some_and(|row| matches!(row.listing, Listing::Unnamed(_)))
    }

    pub fn addon_kind(&self) -> Option<AddonKind> {
        match &self.row {
            Row::Addon(row) => row.listing.kind(),
            Row::File(_) => Some(AddonKind::File),
            Row::Pack { .. }
            | Row::Folder(..)
            | Row::Setting(..)
            | Row::Include(..)
            | Row::OnDisk(_) => None,
        }
    }

    pub fn modrinth(&self) -> Option<&ModrinthAddon> {
        match self.addon() {
            Some(AddonSource::Modrinth(addon)) => Some(addon),
            _ => None,
        }
    }

    pub fn modrinth_version_id(&self) -> Option<&str> {
        let pin = exact_version(self.modrinth()?.version.as_deref())?;

        looks_like_version_id(pin).then_some(pin)
    }

    pub fn channel(&self) -> Option<Channel> {
        self.addon().and_then(AddonSource::channel)
    }

    pub fn version(&self) -> Version {
        match &self.row {
            Row::Addon(row) => row.version.clone(),
            Row::Pack { version, .. } => Version::Other(version.clone()),
            Row::Setting(setting, fields) => {
                let mut versions = fields.iter().filter(|field| field.is_a_version());
                let has_one = versions.clone().next().is_some();
                match versions.find_map(|field| field.value.clone()) {
                    None if has_one && *setting == Setting::Platform => Version::Latest(None),
                    written => Version::Other(written),
                }
            }
            Row::Folder(_, fields) | Row::Include(_, fields) => Version::Other(
                fields
                    .iter()
                    .filter(|field| field.is_a_version())
                    .find_map(|field| field.value.clone()),
            ),
            Row::File(row) => Version::Other(row.version.clone()),
            Row::OnDisk(_) => Version::Other(None),
        }
    }

    pub fn is_pinned(&self) -> bool {
        matches!(self.version(), Version::Pinned(_))
    }

    pub fn follows_latest(&self) -> bool {
        matches!(self.version(), Version::Latest(_))
    }

    pub fn version_request(&self) -> VersionRequest<'_> {
        let version = self.addon_row().and_then(|row| row.version.number());

        VersionRequest::of(version, self.channel())
    }

    pub fn sha512(&self) -> Option<&str> {
        self.addon_row()?.sha512.as_deref()
    }

    pub fn is_disabled(&self) -> bool {
        match &self.row {
            Row::Addon(row) => row.is_disabled,
            Row::File(row) => row.is_disabled,
            Row::Pack { .. }
            | Row::Folder(..)
            | Row::Setting(..)
            | Row::Include(..)
            | Row::OnDisk(_) => false,
        }
    }

    pub fn fields(&self) -> &[EntryField] {
        match &self.row {
            Row::Pack { fields, .. }
            | Row::Folder(_, fields)
            | Row::Setting(_, fields)
            | Row::Include(_, fields) => fields,
            Row::Addon(row) => &row.fields,
            Row::File(_) | Row::OnDisk(_) => &[],
        }
    }

    pub fn field(&self, name: &str) -> Option<&EntryField> {
        self.fields().iter().find(|field| field.name == name)
    }

    pub fn details(&self) -> &[(&'static str, String)] {
        match &self.row {
            Row::Pack { details, .. } => details,
            Row::Addon(row) => &row.details,
            Row::File(row) => &row.details,
            Row::Folder(..) | Row::Setting(..) | Row::Include(..) | Row::OnDisk(_) => &[],
        }
    }

    pub fn on_disk(&self) -> Option<&OnDisk> {
        match &self.row {
            Row::OnDisk(found) => Some(found),
            Row::Addon(row) => row.on_disk.as_ref(),
            Row::File(row) => row.on_disk.as_ref(),
            Row::Pack { .. } | Row::Folder(..) | Row::Setting(..) | Row::Include(..) => None,
        }
    }

    pub fn node_name(&self) -> &'static str {
        match &self.row {
            Row::Pack { .. } | Row::OnDisk(_) => "",
            Row::Folder(Folder::Directory, _) => Directory::NODE_NAME,
            Row::Folder(Folder::Group(_), _) => Group::NODE_NAME,
            Row::Folder(Folder::Package, _) => Package::NODE_NAME,
            Row::Include(..) => Include::NODE_NAME,
            Row::Addon(_) | Row::File(_) => Addon::NODE_NAME,
            Row::Setting(setting, _) => match setting {
                Setting::Platform => Platform::NODE_NAME,
                Setting::Target => Target::NODE_NAME,
                Setting::Meta => TargetMeta::NODE_NAME,
                Setting::Build => PackageBuild::NODE_NAME,
                Setting::Execute => ExecuteStep::NODE_NAME,
                Setting::Select => PackageSelection::NODE_NAME,
                Setting::Exclude => Exclude::NODE_NAME,
                Setting::Unknown(node) => node,
            },
        }
    }

    pub fn is_on_disk(&self) -> bool {
        matches!(self.row, Row::OnDisk(_))
    }

    pub fn is_copied_folder(&self) -> bool {
        self.addon_row()
            .is_some_and(|row| row.listing.kind() == Some(AddonKind::Folder))
    }

    pub fn holds_entries(&self) -> bool {
        let can_hold = match &self.row {
            Row::Pack { .. }
            | Row::Folder(..)
            | Row::Setting(Setting::Build, _)
            | Row::OnDisk(OnDisk::Folder(_)) => true,
            Row::Addon(_) => self.is_copied_folder(),
            Row::Setting(..) | Row::Include(..) | Row::File(_) | Row::OnDisk(_) => false,
        };

        can_hold || !self.children.is_empty()
    }

    pub fn walk(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
        let mut waiting: Vec<&Entry> = entries.iter().rev().collect();

        std::iter::from_fn(move || {
            let entry = waiting.pop()?;
            waiting.extend(entry.children.iter().rev());

            Some(entry)
        })
    }

    pub fn lineage<'a>(entries: &'a [Entry], id: &EntryId) -> Option<Vec<&'a Entry>> {
        entries.iter().find_map(|entry| {
            if entry.id == *id {
                return Some(vec![entry]);
            }
            let mut below = Entry::lineage(&entry.children, id)?;
            below.insert(0, entry);

            Some(below)
        })
    }

    pub fn effective_side(entries: &[Entry], id: &EntryId) -> Option<Side> {
        let lineage = Entry::lineage(entries, id)?;

        lineage.iter().rev().find_map(|entry| entry.side)
    }

    pub fn effective_overwrite(entries: &[Entry], id: &EntryId) -> Option<bool> {
        let lineage = Entry::lineage(entries, id)?;

        lineage.iter().rev().find_map(|entry| entry.overwrite)
    }

    pub fn header_above<'a>(entries: &'a [Entry], id: &EntryId) -> Option<&'a Arc<PackHeader>> {
        let lineage = Entry::lineage(entries, id)?;

        lineage.iter().rev().find_map(|entry| entry.group_header())
    }

    pub fn group_header(&self) -> Option<&Arc<PackHeader>> {
        match &self.row {
            Row::Folder(Folder::Group(header), _) => Some(header),
            _ => None,
        }
    }

    pub fn modrinth_projects(entries: &[Entry], side: Side) -> Vec<String> {
        Entry::walk(entries)
            .filter(|entry| {
                let own = entry.side.unwrap_or_default();

                own == Side::Both || own == side
            })
            .filter_map(|entry| Some(entry.modrinth()?.id.clone()))
            .collect()
    }

    pub fn inner_folder(&self) -> String {
        if !matches!(self.row, Row::Folder(Folder::Directory, _)) {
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
            .filter(|entry| matches!(entry.row, Row::Folder(Folder::Directory, _)))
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
