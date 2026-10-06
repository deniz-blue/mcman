use serde::{Deserialize, Serialize};

use crate::{
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        relative_path::RelativePath,
    },
    modpack::packwiz::error::PackwizError,
    package::source::download::Download,
    platform::Side,
};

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
    pub fn from_download(download: &Download) -> Self {
        let (hash_format, hash) = download.checksums.strongest();

        Self {
            name: download.path.file_stem().unwrap_or_default().to_owned(),
            filename: download.path.without_parent(),
            side: None,
            download: PackwizMetafileDownload {
                url: download.url.clone(),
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

    pub fn to_download(&self, path: &RelativePath) -> Result<Download, PackwizError> {
        let directory = path.parent().unwrap_or_default();

        Ok(Download {
            url: self.download.url.clone(),
            path: directory.join(&self.filename),
            checksums: Checksums::new(self.download.hash_format, self.download.hash.clone())
                .map_err(PackwizError::invalid_checksums(path))?,
            size: None,
        })
    }
}
