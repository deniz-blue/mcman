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
        Addon, AddonKind, AddonMeta, AddonSource,
    },
    manifest::{Directory, Line, PackageSelection, Target, TargetType},
    package::build::PackageBuild,
    platform::PlatformKind,
    version::exact_version,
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

pub fn addon_name(addon: &Addon) -> String {
    let written = addon.meta.name.clone();

    written.unwrap_or_else(|| entry_name(&addon.source))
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    pub name: String,
    pub folder: String,
    pub problem: Option<String>,
    pub meta: AddonMeta,
    pub version: Option<String>,
    pub is_disabled: bool,
    pub group_header: Option<Arc<PackHeader>>,
    pub item: Item,
    pub on_disk: Option<OnDisk>,
    pub children: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Pack,
    Line(Line),
    Select(PackageSelection),
    Addon(AddonItem),
    File,
    Folder,
    OnDisk,
    AsWritten(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddonItem {
    pub listing: Listing,
    pub locked: Option<AddonSource>,
    pub sha512: Option<String>,
    pub listed_in: ListedIn,
    pub is_pinned: bool,
}

impl AddonItem {
    pub fn of(listing: Listing) -> Self {
        Self {
            listing,
            locked: None,
            sha512: None,
            listed_in: ListedIn::Pack,
            is_pinned: false,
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

    pub fn name(&self) -> String {
        let name = self.path().file_name().unwrap_or_default();

        name.to_string_lossy().into_owned()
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

impl Entry {
    pub fn new(id: EntryId, name: impl Into<String>, item: Item) -> Self {
        Self {
            id,
            name: name.into(),
            folder: String::new(),
            problem: None,
            meta: AddonMeta::default(),
            version: None,
            is_disabled: false,
            group_header: None,
            item,
            on_disk: None,
            children: Vec::new(),
        }
    }

    pub fn addon_item(&self) -> Option<&AddonItem> {
        let Item::Addon(addon) = &self.item else {
            return None;
        };

        Some(addon)
    }

    pub fn addon(&self) -> Option<&AddonSource> {
        let addon = self.addon_item()?;

        addon.locked.as_ref().or_else(|| addon.listing.addon())
    }

    pub fn target(&self) -> Option<&Target> {
        let Item::Line(Line::Target(target)) = &self.item else {
            return None;
        };

        Some(target)
    }

    pub fn is_a_client_target(&self) -> bool {
        self.target()
            .is_some_and(|target| target.kind == TargetType::Client)
    }

    pub fn is_an_addon(&self) -> bool {
        matches!(self.item, Item::Addon(_) | Item::File)
    }

    pub fn is_a_group(&self) -> bool {
        matches!(self.item, Item::Line(Line::Group(_)))
    }

    pub fn is_a_directory(&self) -> bool {
        matches!(self.item, Item::Folder | Item::Line(Line::Directory { .. }))
    }

    pub fn addon_kind(&self) -> Option<AddonKind> {
        if matches!(self.item, Item::File) {
            return Some(AddonKind::File);
        }

        self.addon_item()?.listing.kind()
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

    pub fn is_pinned(&self) -> bool {
        self.addon_item().is_some_and(|addon| addon.is_pinned)
    }

    pub fn follows_latest(&self) -> bool {
        if let Item::Line(Line::Platform(platform)) = &self.item {
            return platform.follows_latest();
        }
        let written = self.addon_item().and_then(|addon| addon.listing.addon());

        !self.is_pinned() && written.is_some_and(AddonSource::follows_latest)
    }

    pub fn version_request(&self) -> VersionRequest<'_> {
        let version = self
            .version
            .as_deref()
            .filter(|_| self.addon_item().is_some());

        VersionRequest::of(version, self.channel())
    }

    pub fn node_name(&self) -> &'static str {
        match &self.item {
            Item::Pack | Item::OnDisk => "",
            Item::Folder => Directory::NODE_NAME,
            Item::Line(line) => line.node_name(),
            Item::Select(_) => PackageSelection::NODE_NAME,
            Item::Addon(_) | Item::File => Addon::NODE_NAME,
            Item::AsWritten(node) => node,
        }
    }

    pub fn is_on_disk(&self) -> bool {
        matches!(self.item, Item::OnDisk)
    }

    pub fn is_a_folder_on_disk(&self) -> bool {
        self.is_on_disk() && matches!(self.on_disk, Some(OnDisk::Folder(_)))
    }

    pub fn is_copied_folder(&self) -> bool {
        self.addon_item()
            .is_some_and(|addon| addon.listing.kind() == Some(AddonKind::Folder))
    }

    pub fn holds_entries(&self) -> bool {
        let can_hold = match &self.item {
            Item::Pack
            | Item::Folder
            | Item::Line(Line::Group(_) | Line::Directory { .. } | Line::Package(_)) => true,
            Item::Addon(_) => self.is_copied_folder(),
            Item::OnDisk => self.is_a_folder_on_disk(),
            Item::AsWritten(node) => *node == PackageBuild::NODE_NAME,
            Item::Line(_) | Item::Select(_) | Item::File => false,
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

        lineage.iter().rev().find_map(|entry| entry.meta.side)
    }

    pub fn effective_overwrite(entries: &[Entry], id: &EntryId) -> Option<bool> {
        let lineage = Entry::lineage(entries, id)?;

        lineage.iter().rev().find_map(|entry| entry.meta.overwrite)
    }

    pub fn modrinth_projects(entries: &[Entry], side: Side) -> Vec<String> {
        Entry::walk(entries)
            .filter(|entry| {
                let own = entry.meta.side.unwrap_or_default();

                own == Side::Both || own == side
            })
            .filter_map(|entry| Some(entry.modrinth()?.id.clone()))
            .collect()
    }

    pub fn inner_folder(&self) -> String {
        if !self.is_a_directory() {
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

        for entry in entries.iter().filter(|entry| entry.is_a_directory()) {
            if entry.inner_folder() == folder {
                found.push(entry);
            }
            found.extend(Entry::directories_installing_to(&entry.children, folder));
        }

        found
    }

    pub fn find<'a>(entries: &'a [Entry], id: &EntryId) -> Option<&'a Entry> {
        Entry::walk(entries).find(|entry| entry.id == *id)
    }

    pub fn target_named<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
        Entry::walk(entries).find(|entry| entry.target().is_some() && entry.name == name)
    }

    pub fn addon_named<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
        Entry::walk(entries).find(|entry| {
            entry.addon_item().is_some() && !entry.is_copied_folder() && entry.name == name
        })
    }

    pub fn holder_of(entries: &[Entry], id: &EntryId) -> Option<EntryId> {
        let lineage = Entry::lineage(entries, id)?;

        lineage.iter().rev().nth(1).map(|holder| holder.id.clone())
    }

    pub fn has_addon(entries: &[Entry], addon: &AddonSource) -> bool {
        let kind = addon.kind();
        let name = entry_name(addon);

        Entry::walk(entries).any(|entry| entry.addon_kind() == Some(kind) && entry.name == name)
    }

    pub fn is_a_directory_or_group(&self) -> bool {
        self.is_a_directory() || self.is_a_group()
    }
}
