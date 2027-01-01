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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetEntry {
    pub declared_as: DeclaredAs,
    pub label: String,
    pub directory: RelativePath,
    pub meta: AddonMeta,
    pub minecraft: Option<String>,
    pub resolved: Entry,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackageCacheKey(pub blake3::Hash);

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

    pub fn declared_addon(&self) -> Option<&AddonSource> {
        match self.declared_as {
            DeclaredAs::Use => self.resolved.addon.as_ref(),
            DeclaredAs::Include(_) | DeclaredAs::Package(_) => None,
        }
    }

    pub fn reads_local_files(&self) -> bool {
        let inputs = self.resolved.input.values();

        inputs
            .chain([&self.resolved])
            .filter_map(|entry| entry.addon.as_ref())
            .any(|addon| !addon.is_pinned_by_lockfile())
    }

    pub fn addon_of_output_file(&self, index: usize) -> Option<&AddonSource> {
        let listed = self.resolved.output.get(index)?.addon.as_ref();

        listed.or(self.resolved.addon.as_ref().filter(|_| index == 0))
    }

    pub fn downloads_if_only_downloads(&self) -> Option<Vec<DownloadAddon>> {
        if self.build().is_some() || self.reads_local_files() {
            return None;
        }

        self.resolved.output.iter().map(File::download).collect()
    }

    pub fn package_cache_key(&self) -> PackageCacheKey {
        if self.downloads_if_only_downloads().is_some() {
            return PackageCacheKey::of_files(&self.resolved.output);
        }

        PackageCacheKey::of(Hashed {
            addon: self.resolved.addon.as_ref(),
            input: Some(&self.resolved.input),
            output: unlisted(&self.resolved.output),
            build: self.build().map(|build| build.to_named_kdl().to_string()),
        })
    }
}

impl PackageCacheKey {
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
