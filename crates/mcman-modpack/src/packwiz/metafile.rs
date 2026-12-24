use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums, ChecksumsError},
    relative_path::RelativePath,
};
use mcman_types::Side;
use serde::{Deserialize, Serialize};

pub const CURSEFORGE_DOWNLOAD_MODE: &str = "metadata:curseforge";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafile {
    pub name: String,
    pub filename: RelativePath,
    #[serde(default)]
    pub side: Side,
    pub download: PackwizMetafileDownload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<PackwizMetafileUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<PackwizOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizOption {
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    // packwiz leaves `default` out when it is false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafileDownload {
    pub url: String,
    pub hash: String,
    pub hash_format: ChecksumAlgorithm,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafileUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modrinth: Option<PackwizModrinthUpdate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curseforge: Option<PackwizCurseForgeUpdate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizModrinthUpdate {
    pub mod_id: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackwizListedMetafile {
    ByUrl(PackwizMetafile),
    OnCurseForge(PackwizCurseForgeMetafile),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizCurseForgeMetafile {
    pub name: String,
    pub filename: RelativePath,
    #[serde(default)]
    pub side: Side,
    pub download: PackwizCurseForgeDownload,
    pub update: PackwizCurseForgeUpdates,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<PackwizOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizCurseForgeDownload {
    pub hash_format: String,
    pub hash: String,
    #[serde(default)]
    pub mode: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackwizCurseForgeUpdates {
    pub curseforge: PackwizCurseForgeUpdate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizCurseForgeUpdate {
    pub file_id: u64,
    pub project_id: u64,
}

impl PackwizCurseForgeMetafile {
    pub fn file_id(&self) -> u64 {
        self.update.curseforge.file_id
    }

    pub fn file_path(&self, metafile_path: &RelativePath) -> RelativePath {
        metafile_path
            .parent()
            .unwrap_or_default()
            .join(&self.filename)
    }

    pub fn checksums(&self) -> Option<Checksums> {
        let algorithm = ChecksumAlgorithm::named(&self.download.hash_format)?;

        Checksums::new(algorithm, self.download.hash.clone()).ok()
    }
}

#[derive(Deserialize)]
pub(crate) struct PackwizDownloadMethod {
    pub name: String,
    pub download: PackwizDownloadMode,
}

#[derive(Deserialize)]
pub(crate) struct PackwizDownloadMode {
    #[serde(default)]
    pub mode: String,
}

impl PackwizDownloadMode {
    pub fn is_by_curseforge(&self) -> bool {
        self.mode == CURSEFORGE_DOWNLOAD_MODE
    }

    pub fn is_by_url(&self) -> bool {
        // packwiz leaves `mode` out, or writes "url", when `download.url` is how to get the file.
        matches!(self.mode.as_str(), "" | "url")
    }
}

impl PackwizMetafile {
    pub fn new(path: &RelativePath, url: String, checksums: &Checksums) -> Self {
        let (hash_format, hash) = checksums.strongest();

        Self {
            name: path.file_stem().unwrap_or_default().to_owned(),
            filename: path.without_parent(),
            side: Side::Both,
            download: PackwizMetafileDownload {
                url,
                hash: hash.to_owned(),
                hash_format,
            },
            update: None,
            option: None,
        }
    }

    pub fn file_path(&self, metafile_path: &RelativePath) -> RelativePath {
        metafile_path
            .parent()
            .unwrap_or_default()
            .join(&self.filename)
    }

    pub fn checksums(&self) -> Result<Checksums, ChecksumsError> {
        Checksums::new(self.download.hash_format, self.download.hash.clone())
    }
}
