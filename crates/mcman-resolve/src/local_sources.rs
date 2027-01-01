use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

use mcman_kdl::KdlRead;
use mcman_model::{
    addons::AddonSource,
    manifest::{Group, Include, Manifest},
};
use miette::{IntoDiagnostic, Result};

#[derive(Debug, Default)]
pub struct LocalSources {
    pub inside: Vec<PathBuf>,
    pub outside: Vec<PathBuf>,
}

impl LocalSources {
    pub fn read(manifest_path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(manifest_path).into_diagnostic()?;
        let manifest = Manifest::parse_from_str(&manifest_path.to_string_lossy(), &text)?;
        let mut named = BTreeSet::new();
        collect(&manifest.root, &mut named);

        let mut sources = Self::default();
        for path in named.into_iter().filter(|path| path.is_relative()) {
            let path = path_clean::clean(path);
            match path.components().next() {
                Some(Component::ParentDir) => sources.outside.push(path),
                _ => sources.inside.push(path),
            }
        }

        Ok(sources)
    }
}

pub fn path_read_by(source: &AddonSource) -> Option<&Path> {
    match source {
        AddonSource::File(file) => Some(&file.from),
        AddonSource::Folder(folder) => Some(&folder.from),
        _ => None,
    }
}

pub fn pack_folder_or_file(include: &Include) -> Option<&Path> {
    path_read_by(&include.source).map(read_by_including)
}

pub(crate) fn read_by_including(pack: &Path) -> &Path {
    let is_a_folder_pack = pack
        .extension()
        .is_some_and(|extension| extension == "toml" || extension == "json");

    match pack.parent() {
        Some(folder) if is_a_folder_pack => folder,
        _ => pack,
    }
}

fn collect(group: &Group, named: &mut BTreeSet<PathBuf>) {
    for directory in &group.directories {
        let addons = directory.addons.iter().map(|addon| &addon.value.source);
        let inputs = directory
            .packages
            .iter()
            .flat_map(|package| package.value.inputs.iter().map(|input| &input.value.source));
        let read = addons.chain(inputs).filter_map(path_read_by);
        named.extend(read.map(Path::to_owned));
    }
    let includes = group.includes.iter();
    let packs = includes.filter_map(|include| pack_folder_or_file(&include.value));
    named.extend(packs.map(Path::to_owned));
    for subgroup in &group.subgroups {
        collect(&subgroup.value, named);
    }
}
