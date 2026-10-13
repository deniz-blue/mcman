use std::collections::BTreeMap;

use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use serde::Serialize;

use crate::packwiz::{
    error::PackwizError,
    metafile::PackwizMetafile,
    pack::{
        PackwizFile, PackwizIndex, PackwizIndexReference, PackwizPack, INDEX_TOML, PACK_FORMAT,
        PACK_TOML,
    },
};

pub const HASH_FORMAT: ChecksumAlgorithm = ChecksumAlgorithm::Sha256;

pub struct PackwizPackHeader {
    pub name: String,
    pub author: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub versions: BTreeMap<String, String>,
}

pub struct PackwizTextFile {
    pub path: RelativePath,
    pub text: String,
}

#[derive(Default)]
pub struct PackwizPackBuilder {
    indexed: Vec<PackwizFile>,
    texts: Vec<PackwizTextFile>,
}

impl PackwizPackBuilder {
    pub fn add_file(&mut self, path: RelativePath, hash: String, preserve: bool) {
        self.indexed.push(PackwizFile {
            file: path,
            hash,
            metafile: false,
            preserve,
        });
    }

    pub fn add_metafile(
        &mut self,
        destination: &RelativePath,
        metafile: &PackwizMetafile,
    ) -> Result<(), PackwizError> {
        let text = to_toml(destination.with_extension("pw.toml"), metafile)?;

        self.indexed.push(PackwizFile {
            file: text.path.clone(),
            hash: HASH_FORMAT.digest(text.text.as_bytes()),
            metafile: true,
            preserve: false,
        });
        self.texts.push(text);

        Ok(())
    }

    pub fn finish(
        mut self,
        header: PackwizPackHeader,
    ) -> Result<Vec<PackwizTextFile>, PackwizError> {
        self.indexed
            .sort_by(|left, right| left.file.cmp(&right.file));

        let index = PackwizIndex {
            hash_format: HASH_FORMAT,
            files: self.indexed,
        };
        let index = to_toml(RelativePath::parse(INDEX_TOML)?, &index)?;

        let pack = PackwizPack {
            name: header.name,
            author: header.author,
            version: header.version,
            description: header.description,
            pack_format: PACK_FORMAT.to_owned(),
            index: PackwizIndexReference {
                file: index.path.clone(),
                hash_format: HASH_FORMAT,
                hash: HASH_FORMAT.digest(index.text.as_bytes()),
            },
            versions: header.versions,
        };
        let pack = to_toml(RelativePath::parse(PACK_TOML)?, &pack)?;

        self.texts.push(index);
        self.texts.push(pack);

        Ok(self.texts)
    }
}

fn to_toml(path: RelativePath, value: &impl Serialize) -> Result<PackwizTextFile, PackwizError> {
    let text = toml::to_string_pretty(value).map_err(|source| PackwizError::Serialize {
        path: path.clone(),
        source,
    })?;

    Ok(PackwizTextFile { path, text })
}
