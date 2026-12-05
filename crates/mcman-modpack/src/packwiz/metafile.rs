use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums, ChecksumsError},
    relative_path::RelativePath,
};
use mcman_types::Side;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafile {
    pub name: String,
    pub filename: RelativePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<PackwizSide>,
    pub download: PackwizMetafileDownload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<PackwizMetafileUpdate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackwizSide {
    Client,
    Server,
    Both,
}

impl From<Side> for PackwizSide {
    fn from(side: Side) -> Self {
        match side {
            Side::Client => Self::Client,
            Side::Server => Self::Server,
        }
    }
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizModrinthUpdate {
    pub mod_id: String,
    pub version: String,
}

impl PackwizMetafile {
    pub fn new(path: &RelativePath, url: String, checksums: &Checksums) -> Self {
        let (hash_format, hash) = checksums.strongest();

        Self {
            name: path.file_stem().unwrap_or_default().to_owned(),
            filename: path.without_parent(),
            side: None,
            download: PackwizMetafileDownload {
                url,
                hash: hash.to_owned(),
                hash_format,
            },
            update: None,
        }
    }

    pub fn only_side(&self) -> Option<Side> {
        match self.side? {
            PackwizSide::Client => Some(Side::Client),
            PackwizSide::Server => Some(Side::Server),
            PackwizSide::Both => None,
        }
    }

    pub fn supports(&self, side: Side) -> bool {
        self.only_side().is_none_or(|only| only == side)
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
