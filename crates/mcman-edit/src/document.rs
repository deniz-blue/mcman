use std::{
    collections::HashMap,
    fmt,
    path::{Path, PathBuf},
};

use dyn_clone::DynClone;
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_kdl::KdlNamedNode;
use mcman_model::{
    addons::{modrinth::ModrinthAddon, Addon},
    manifest::TargetType,
    platform::{Platform, PlatformKind},
};
use mcman_types::Side;

use crate::{
    Actions, Edit, EditError, Entry, EntryField, EntryId, FileContents, InsertionPoint, Item,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackHeader {
    pub name: String,
    pub minecraft: Option<String>,
    pub loaders: Vec<String>,
    pub platforms: Vec<Platform>,
    pub targets: Vec<TargetSummary>,
}

impl PackHeader {
    pub fn platform_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .platforms
            .iter()
            .filter(|platform| platform.kind != PlatformKind::Minecraft)
            .map(Platform::type_name)
            .collect();
        if self.platforms.is_empty() {
            names = self.loaders.iter().map(String::as_str).collect();
        }
        let mut seen = Vec::new();
        names.retain(|name| {
            let is_new = !seen.contains(name);
            seen.push(*name);

            is_new
        });

        names
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineProblem {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for LineProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetSummary {
    pub name: String,
    pub kind: TargetType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRewrite {
    pub path: PathBuf,
    pub before: Option<FileContents>,
    pub after: Option<FileContents>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentKind {
    Manifest,
    Modpack,
    Instance,
}

pub trait PackDocument: DynClone + Send + Sync {
    fn kind(&self) -> DocumentKind;

    fn header(&self) -> PackHeader;

    fn manifest(&self) -> Option<&Path> {
        None
    }

    fn entries(&self) -> Vec<Entry>;

    fn pack_entry(&self) -> Entry {
        self.header().pack_entry()
    }

    fn actions(&self, entry: &Entry) -> Actions;

    fn fields(&self, _id: &EntryId) -> Vec<EntryField> {
        Vec::new()
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        if *id == EntryId::of_the_pack() {
            self.header().version_details()
        } else {
            Vec::new()
        }
    }

    fn takes(&self, entry: &Entry) -> Vec<&'static str> {
        if matches!(entry.item, Item::Pack { .. } | Item::Folder) {
            vec![Addon::NODE_NAME]
        } else {
            Vec::new()
        }
    }

    fn holds_only_downloads(&self) -> bool {
        self.kind() != DocumentKind::Manifest
    }

    fn builds_targets(&self) -> bool {
        self.kind() == DocumentKind::Manifest
    }

    fn can_be_checked(&self) -> bool {
        self.kind() == DocumentKind::Manifest
    }

    fn entries_can_be_reordered(&self) -> bool {
        self.kind() == DocumentKind::Manifest
    }

    fn every_written_entry_has_a_page(&self) -> bool {
        self.kind() == DocumentKind::Manifest
    }

    fn can_be_saved_as(&self) -> bool {
        self.kind() != DocumentKind::Instance
    }

    fn warning_before_editing(&self) -> Option<&'static str> {
        None
    }

    fn entries_in_target(&self, _target: &EntryId) -> Vec<EntryId> {
        Vec::new()
    }

    fn side_choices(&self) -> &'static [Option<Side>];

    fn listed_checksums(&self) -> &'static [ChecksumAlgorithm] {
        &[]
    }

    fn hashes_to_identify(&self) -> Vec<String> {
        Vec::new()
    }

    fn identify_files(&mut self, _by_sha512: &HashMap<String, ModrinthAddon>) {}

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError>;

    fn changes(&self) -> Vec<FileRewrite>;

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError>;

    fn projects_present(&self, _place: &InsertionPoint, side: Side) -> Vec<String> {
        Entry::modrinth_projects(&self.entries(), side)
    }

    fn problems(&self) -> Vec<LineProblem> {
        Vec::new()
    }

    fn entries_to_resolve_again(&self) -> Vec<String> {
        Vec::new()
    }
}

impl dyn PackDocument {
    pub fn duplicate(&self) -> Box<dyn PackDocument> {
        dyn_clone::clone_box(self)
    }
}
