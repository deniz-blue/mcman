use std::collections::BTreeMap;

use mcman_io::{checksum::Checksums, relative_path::RelativePath};
use mcman_kdl::{KdlNamedNode, KdlWrite};
use serde::{Deserialize, Serialize};

use crate::{
    addons::{download::DownloadAddon, AddonSource},
    lockfile::line_of,
    package::{artifact::PackageArtifact, source::PinnedInput, ResolvedPackage},
    platform::Platform,
};

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub addon: Option<AddonSource>,
    pub version: Option<String>,
    pub build: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub input: BTreeMap<String, Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<File>,
    pub kdl: Option<String>,
}

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub path: RelativePath,
    pub url: Option<String>,
    #[serde(flatten)]
    pub checksums: Option<Checksums>,
    pub size: Option<u64>,
    pub from: Option<RelativePath>,
}

impl Entry {
    pub fn of_platform(platform: &Platform) -> Self {
        Self {
            version: platform.version.clone(),
            build: platform.build.clone(),
            ..Self::default()
        }
    }

    pub fn platform(&self, written: &Platform) -> Platform {
        Platform {
            kind: written.kind,
            version: self.version.clone(),
            build: self.build.clone(),
        }
    }

    pub fn of_packages(addon: Option<AddonSource>, packages: &[ResolvedPackage]) -> Self {
        let mut entry = Self {
            addon,
            ..Self::default()
        };

        for package in packages {
            let is_built = package.recipe.build.is_some();
            for input in &package.inputs {
                match input {
                    PinnedInput::Download(download) if is_built => {
                        let needed = Self {
                            output: vec![File::from(download)],
                            ..Self::default()
                        };
                        entry.input.insert(input_key(download), needed);
                    }
                    PinnedInput::Download(download) => entry.output.push(File::from(download)),
                    PinnedInput::Profile(profile) => {
                        entry.output.push(File::made_at(profile.path.clone()));
                    }
                    PinnedInput::Git(_)
                    | PinnedInput::Folder(_)
                    | PinnedInput::Archive(_)
                    | PinnedInput::Text(_) => {}
                }
            }
            let artifacts = package.recipe.artifacts.iter();
            entry.output.extend(artifacts.map(File::from));
        }

        entry
    }

    pub fn downloads(&self) -> impl Iterator<Item = DownloadAddon> + '_ {
        self.output.iter().filter_map(File::download)
    }

    pub fn input_download(&self) -> Option<DownloadAddon> {
        self.input.values().flat_map(Self::downloads).next()
    }
}

impl File {
    fn made_at(path: RelativePath) -> Self {
        Self {
            path,
            url: None,
            checksums: None,
            size: None,
            from: None,
        }
    }

    pub fn download(&self) -> Option<DownloadAddon> {
        Some(DownloadAddon {
            url: self.url.clone()?,
            path: self.path.clone(),
            checksums: Some(self.checksums.clone()?),
            size: self.size,
        })
    }

    pub fn artifact(&self) -> PackageArtifact {
        PackageArtifact {
            from: self.from.clone().unwrap_or_else(|| self.path.clone()),
            to: Some(self.path.clone()),
        }
    }
}

impl From<&DownloadAddon> for File {
    fn from(download: &DownloadAddon) -> Self {
        Self {
            url: Some(download.url.clone()),
            checksums: download.checksums.clone(),
            size: download.size,
            ..Self::made_at(download.path.clone())
        }
    }
}

impl From<&PackageArtifact> for File {
    fn from(artifact: &PackageArtifact) -> Self {
        let path = artifact.destination();

        Self {
            from: (artifact.from != path).then(|| artifact.from.clone()),
            ..Self::made_at(path)
        }
    }
}

fn input_key(download: &DownloadAddon) -> String {
    let written = DownloadAddon {
        checksums: None,
        size: None,
        ..download.clone()
    };

    line_of(&AddonSource::Download(written).to_kdl(<AddonSource as KdlNamedNode>::NODE_NAME))
}
