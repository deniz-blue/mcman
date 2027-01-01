use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_kdl::KdlNamedNode;
use mcman_types::Side;
use serde::Serialize;

use crate::{
    addons::{download::DownloadAddon, AddonMeta, AddonSource},
    lockfile::{Entry, File},
    manifest::{EntryNodeKind, Include, Package},
    package::build::PackageBuild,
    platform::Platform,
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ResolvedTarget {
    pub name: String,
    pub platforms: Vec<Platform>,
    pub entries: Vec<TargetEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclaredAs {
    Use,
    Include(Include),
    Package(Package),
}

/// A manifest entry's share of a target. `contents` is what the lockfile keeps for it, with
/// what the lockfile leaves out filled in again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetEntry {
    pub declared_as: DeclaredAs,
    pub label: String,
    pub directory: RelativePath,
    pub meta: AddonMeta,
    pub minecraft: Option<String>,
    pub contents: Entry,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContentsHash(pub blake3::Hash);

#[derive(Serialize)]
struct Hashed<'a> {
    addon: Option<&'a AddonSource>,
    input: Option<&'a BTreeMap<String, Entry>>,
    output: Vec<File>,
    build: Option<String>,
}

impl ResolvedTarget {
    pub fn entries_on(&self, side: Side) -> impl Iterator<Item = &TargetEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.meta.installs_on(side))
    }
}

impl DeclaredAs {
    pub fn kind(&self) -> EntryNodeKind {
        match self {
            Self::Use => EntryNodeKind::Use,
            Self::Include(_) => EntryNodeKind::Include,
            Self::Package(_) => EntryNodeKind::Package,
        }
    }
}

impl TargetEntry {
    pub fn build(&self) -> Option<&PackageBuild> {
        match &self.declared_as {
            DeclaredAs::Package(package) => package.build.as_ref(),
            DeclaredAs::Use | DeclaredAs::Include(_) => None,
        }
    }

    pub fn reads_local_files(&self) -> bool {
        let inputs = self.contents.input.values();

        inputs
            .chain([&self.contents])
            .filter_map(|entry| entry.addon.as_ref())
            .any(|addon| !addon.is_pinned_by_lockfile())
    }

    /// The first file of a `use` stands for the addon itself.
    pub fn addon_of(&self, output: usize) -> Option<&AddonSource> {
        let listed = self.contents.output.get(output)?.addon.as_ref();

        listed.or(self.contents.addon.as_ref().filter(|_| output == 0))
    }

    /// The downloads that are the whole of the entry, if it is nothing else.
    pub fn plain_downloads(&self) -> Option<Vec<DownloadAddon>> {
        if self.build().is_some() || self.reads_local_files() {
            return None;
        }

        self.contents.output.iter().map(File::download).collect()
    }

    pub fn contents_hash(&self) -> ContentsHash {
        if self.plain_downloads().is_some() {
            return ContentsHash::of_files(&self.contents.output);
        }

        ContentsHash::of(Hashed {
            addon: self.contents.addon.as_ref(),
            input: Some(&self.contents.input),
            output: unlisted(&self.contents.output),
            build: self.build().map(|build| build.to_named_kdl().to_string()),
        })
    }
}

impl ContentsHash {
    pub fn of_files(files: &[File]) -> Self {
        Self::of(Hashed {
            addon: None,
            input: None,
            output: unlisted(files),
            build: None,
        })
    }

    fn of(hashed: Hashed<'_>) -> Self {
        let text = serde_json::to_vec(&hashed).expect("an entry has only text keys");

        Self(blake3::hash(&text))
    }
}

fn unlisted(files: &[File]) -> Vec<File> {
    files
        .iter()
        .map(|file| File {
            addon: None,
            meta: None,
            ..file.clone()
        })
        .collect()
}
