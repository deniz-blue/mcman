use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

use mcman_io::location::Location;
use mcman_kdl::KdlRead;
use mcman_model::{
    addons::AddonSource,
    manifest::{Group, Manifest},
};
use mcman_modpack::{packweave::MODPACK_JSON, packwiz::PACK_TOML};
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
    for include in &group.includes {
        let Some(Location::Path(path)) = include.value.pack().location() else {
            continue;
        };
        let is_a_folder_pack = path
            .file_name()
            .is_some_and(|name| name == PACK_TOML || name == MODPACK_JSON);
        match path.parent() {
            Some(folder) if is_a_folder_pack => named.insert(folder.to_owned()),
            _ => named.insert(path.clone()),
        };
    }
    for subgroup in &group.subgroups {
        collect(&subgroup.value, named);
    }
}
