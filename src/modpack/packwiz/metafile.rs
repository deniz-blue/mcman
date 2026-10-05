use serde::{Deserialize, Serialize};

use crate::{
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        relative_path::RelativePath,
    },
    package::source::download::Download,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PackwizMetafile {
    pub name: String,
    pub filename: RelativePath,
    pub download: PackwizMetafileDownload,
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
            download: PackwizMetafileDownload {
                url: download.url.clone(),
                hash: hash.to_owned(),
                hash_format,
            },
        }
    }

    pub fn to_download(&self, path: &RelativePath) -> Download {
        let directory = path.parent().unwrap_or_default();

        Download {
            url: self.download.url.clone(),
            path: directory.join(&self.filename),
            checksums: Checksums::new(self.download.hash_format, self.download.hash.clone()),
            size: None,
        }
    }
}
