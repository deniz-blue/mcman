use std::collections::BTreeMap;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_kdl::KdlNamedNode;
use serde::{Deserialize, Serialize};

use crate::{
    addons::{download::DownloadAddon, AddonMeta, AddonSource},
    lockfile::line_of,
    platform::{Platform, PlatformKind},
};

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub addon: Option<AddonSource>,
    pub version: Option<String>,
    pub build: Option<String>,
    #[serde(default, skip_serializing_if = "RelativePath::is_root")]
    pub directory: RelativePath,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub input: BTreeMap<String, Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<File>,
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
    pub addon: Option<AddonSource>,
    pub meta: Option<AddonMeta>,
}

impl Entry {
    pub fn to_platform(&self, kind: PlatformKind) -> Platform {
        Platform {
            kind,
            version: self.version.clone(),
            build: self.build.clone(),
        }
    }

    pub fn with_input_download(mut self, download: &DownloadAddon) -> Self {
        let written = AddonSource::Download(DownloadAddon {
            checksums: None,
            size: None,
            ..download.clone()
        });
        let needed = Self {
            output: vec![File::from(download)],
            ..Self::default()
        };
        self.input.insert(line_of(&written.to_named_kdl()), needed);

        self
    }

    pub fn downloads(&self) -> impl Iterator<Item = DownloadAddon> + '_ {
        self.output.iter().filter_map(File::download)
    }

    pub fn input_downloads(&self) -> impl Iterator<Item = DownloadAddon> + '_ {
        self.input.values().flat_map(Self::downloads)
    }

    pub fn download_size(&self) -> u64 {
        let inputs = self.input.values().map(Self::download_size);
        let output = self.downloads().filter_map(|download| download.size);

        output.sum::<u64>() + inputs.sum::<u64>()
    }
}

impl From<&Platform> for Entry {
    fn from(platform: &Platform) -> Self {
        Self {
            version: platform.version.clone(),
            build: platform.build.clone(),
            ..Self::default()
        }
    }
}

impl File {
    pub fn at(path: RelativePath) -> Self {
        Self {
            path,
            url: None,
            checksums: None,
            size: None,
            from: None,
            addon: None,
            meta: None,
        }
    }

    pub fn copied(from: RelativePath, path: RelativePath) -> Self {
        Self {
            from: (from != path).then_some(from),
            ..Self::at(path)
        }
    }

    pub fn offered(name: &str, url: Option<String>) -> Option<Self> {
        let path = RelativePath::parse(name)
            .ok()
            .filter(|path| !path.is_root())?;

        Some(Self {
            url: url.filter(|url| !url.is_empty()),
            ..Self::at(path)
        })
    }

    pub fn checksum(&self, algorithm: ChecksumAlgorithm) -> Option<&str> {
        self.checksums.as_ref()?.get(algorithm)
    }

    pub fn meta_or_default(&self) -> AddonMeta {
        self.meta.clone().unwrap_or_default()
    }

    pub fn is_same_file_as(&self, other: &Self) -> bool {
        match (self.download(), other.download()) {
            (Some(ours), Some(theirs)) => ours.is_same_file_as(&theirs),
            (None, None) => self.checksums == other.checksums,
            (Some(_), None) | (None, Some(_)) => false,
        }
    }

    pub fn source(&self) -> &RelativePath {
        self.from.as_ref().unwrap_or(&self.path)
    }

    pub fn download(&self) -> Option<DownloadAddon> {
        Some(DownloadAddon {
            url: self.url.clone()?,
            path: self.path.clone(),
            checksums: self.checksums.clone(),
            size: self.size,
        })
    }
}

impl From<&DownloadAddon> for File {
    fn from(download: &DownloadAddon) -> Self {
        Self {
            url: Some(download.url.clone()),
            checksums: download.checksums.clone(),
            size: download.size,
            ..Self::at(download.path.clone())
        }
    }
}
