use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums, ChecksumsError},
    relative_path::RelativePath,
};
use serde::{Deserialize, Serialize};

use crate::Side;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafile {
    pub name: String,
    pub filename: RelativePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<PackwizSide>,
    pub download: PackwizMetafileDownload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackwizSide {
    Client,
    Server,
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafileDownload {
    pub url: String,
    pub hash: String,
    pub hash_format: ChecksumAlgorithm,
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
        }
    }

    pub fn supports(&self, side: Side) -> bool {
        match self.side {
            Some(PackwizSide::Client) => side == Side::Client,
            Some(PackwizSide::Server) => side == Side::Server,
            Some(PackwizSide::Both) | None => true,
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
