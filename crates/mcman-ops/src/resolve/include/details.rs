use std::collections::BTreeMap;

use mcman_model::satisfies::LATEST;
use mcman_modpack::{
    curseforge::CurseForgeManifest,
    mrpack::MrpackIndex,
    packweave::{PackweaveLoader, PackweaveManifest},
    packwiz::PackwizPack,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackDetails {
    pub name: String,
    pub author: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub loader_versions: BTreeMap<String, String>,
}

impl From<&PackwizPack> for PackDetails {
    fn from(pack: &PackwizPack) -> Self {
        Self {
            name: pack.name.clone(),
            author: pack.author.clone(),
            version: pack.version.clone(),
            description: pack.description.clone(),
            loader_versions: pack.versions.clone(),
        }
    }
}

impl From<&CurseForgeManifest> for PackDetails {
    fn from(pack: &CurseForgeManifest) -> Self {
        Self {
            name: pack.name.clone(),
            author: Some(pack.author.clone()).filter(|author| !author.is_empty()),
            version: Some(pack.version.clone()).filter(|version| !version.is_empty()),
            description: None,
            loader_versions: pack.loader_versions(),
        }
    }
}

impl From<&PackweaveManifest> for PackDetails {
    fn from(pack: &PackweaveManifest) -> Self {
        let mut loader_versions =
            BTreeMap::from([("minecraft".to_owned(), pack.minecraft.clone())]);
        if let PackweaveLoader::Named(loader) = &pack.loader {
            let version = pack.loader_version.clone();
            loader_versions.insert(loader.clone(), version.unwrap_or_else(|| LATEST.to_owned()));
        }

        Self {
            name: pack.name.clone(),
            author: None,
            version: Some(pack.version.clone()),
            description: None,
            loader_versions,
        }
    }
}

impl From<MrpackIndex> for PackDetails {
    fn from(pack: MrpackIndex) -> Self {
        Self {
            name: pack.name,
            author: None,
            version: Some(pack.version_id),
            description: pack.summary,
            loader_versions: pack.dependencies,
        }
    }
}
