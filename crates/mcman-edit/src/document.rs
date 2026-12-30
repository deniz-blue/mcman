use std::{collections::HashMap, fmt, path::PathBuf};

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
    kdl::KdlPack, Actions, Edit, EditError, Entry, EntryField, EntryId, FileContents,
    InsertionPoint, Item,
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

pub trait PackDocument: DynClone + Send + Sync + 'static {
    fn header(&self) -> PackHeader;

    fn manifest(&self) -> Option<&KdlPack> {
        None
    }

    fn entries(&self) -> Vec<Entry>;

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

    fn warning_before_editing(&self) -> Option<&'static str> {
        None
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
}

impl dyn PackDocument {
    pub fn duplicate(&self) -> Box<dyn PackDocument> {
        dyn_clone::clone_box(self)
    }

    pub fn pack_entry(&self) -> Entry {
        self.manifest()
            .map_or_else(|| self.header().pack_entry(), KdlPack::pack_entry)
    }

    pub fn takes(&self, entry: &Entry) -> Vec<&'static str> {
        if let Some(manifest) = self.manifest() {
            return manifest.takes(entry);
        }
        let is_a_place_for_files = matches!(entry.item, Item::Pack { .. } | Item::Folder);

        is_a_place_for_files
            .then_some(Addon::NODE_NAME)
            .into_iter()
            .collect()
    }

    pub fn entries_in_target(&self, target: &EntryId) -> Vec<EntryId> {
        self.manifest()
            .map(|manifest| manifest.entries_in_target(target))
            .unwrap_or_default()
    }

    pub fn projects_present(&self, place: &InsertionPoint, side: Side) -> Vec<String> {
        self.manifest().map_or_else(
            || Entry::modrinth_projects(&self.entries(), side),
            |manifest| manifest.projects_present(place, side),
        )
    }

    pub fn problems(&self) -> Vec<LineProblem> {
        self.manifest().map(KdlPack::problems).unwrap_or_default()
    }

    pub fn entries_to_resolve_again(&self) -> Vec<String> {
        self.manifest()
            .map(KdlPack::entries_to_resolve_again)
            .unwrap_or_default()
    }
}
