use std::collections::{BTreeMap, BTreeSet};

use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_types::Side;
use serde::Serialize;

use crate::{
    files_by_install_path::{FilesByInstallPath, Insertion, PackedFile},
    packweave::{
        content::{PackweaveContent, PackweaveContentType, PackweaveSide},
        error::PackweaveError,
        pack::{
            PackweaveChannel, PackweaveIndex, PackweaveIndexFile, PackweaveLoader,
            PackweaveManifest, CONTENT_FOLDER, DEFAULT_VERSION, FORMAT_VERSION, INDEX_JSON,
            MODPACK_JSON, OVERRIDES_FOLDER,
        },
    },
};

// packweave leaves this copy of its updater out of index.json: the updater keeps it in step with
// `overrides/packweaver.jar` by itself.
const UNINDEXED_OVERRIDE: &str = "mods/packweaver.jar";

pub struct PackweavePackHeader {
    pub name: String,
    pub version: Option<String>,
    pub minecraft: String,
    pub loader: Option<(String, String)>,
}

pub struct PackweaveTextFile {
    pub path: RelativePath,
    pub text: String,
}

#[derive(Default)]
pub struct PackweavePackBuilder {
    indexed: Vec<PackweaveIndexFile>,
    override_sides: BTreeMap<String, PackweaveSide>,
    content_paths: BTreeSet<RelativePath>,
    overrides: FilesByInstallPath,
    texts: Vec<PackweaveTextFile>,
}

impl PackweavePackBuilder {
    pub fn add_content(
        &mut self,
        kind: PackweaveContentType,
        content: &PackweaveContent,
    ) -> Result<(), PackweaveError> {
        let path = self.unused_content_path(kind, &content.file_name_in_pack())?;
        let text = to_json(path, content)?;

        self.indexed.push(PackweaveIndexFile {
            path: text.path.clone(),
            sha1: ChecksumAlgorithm::Sha1.digest(text.text.as_bytes()),
            side: None,
        });
        self.texts.push(text);

        Ok(())
    }

    pub fn add_override(
        &mut self,
        installed_at: &RelativePath,
        sha1: String,
        side: Side,
    ) -> Result<Option<RelativePath>, PackweaveError> {
        let file = PackedFile {
            hash: sha1.clone(),
            side,
            keeps_player_edits: false,
        };
        if self.overrides.insert(installed_at, file)? == Insertion::AlreadyThere {
            return Ok(None);
        }

        let path = RelativePath::parse(OVERRIDES_FOLDER)?.join(installed_at);
        let side = (side != Side::Both).then(|| PackweaveSide::from(side));
        if let Some(side) = side {
            self.override_sides.insert(installed_at.to_string(), side);
        }
        if installed_at.to_string() != UNINDEXED_OVERRIDE {
            self.indexed.push(PackweaveIndexFile {
                path: path.clone(),
                sha1,
                side,
            });
        }

        Ok(Some(path))
    }

    fn unused_content_path(
        &mut self,
        kind: PackweaveContentType,
        name: &str,
    ) -> Result<RelativePath, PackweaveError> {
        let folder = format!("{CONTENT_FOLDER}/{}", kind.folder_in_pack());
        let mut path = RelativePath::parse(&format!("{folder}/{name}.json"))?;
        let mut number = 1;

        while !self.content_paths.insert(path.clone()) {
            number += 1;
            path = RelativePath::parse(&format!("{folder}/{name}-{number}.json"))?;
        }

        Ok(path)
    }

    pub fn finish(
        mut self,
        header: PackweavePackHeader,
    ) -> Result<Vec<PackweaveTextFile>, PackweaveError> {
        self.indexed
            .sort_by_cached_key(|file| file.path.to_string());
        let index = PackweaveIndex {
            files: self.indexed,
        };

        let (loader, loader_version) = match header.loader {
            Some((loader, version)) => (PackweaveLoader::Named(loader), Some(version)),
            None => (PackweaveLoader::Vanilla, None),
        };
        let manifest = PackweaveManifest {
            name: header.name,
            version: header.version.unwrap_or_else(|| DEFAULT_VERSION.to_owned()),
            minecraft: header.minecraft,
            loader,
            loader_version,
            channel: PackweaveChannel::Release,
            datapacks: None,
            override_sides: self.override_sides,
            format_version: FORMAT_VERSION,
        };

        self.texts
            .push(to_json(RelativePath::parse(INDEX_JSON)?, &index)?);
        self.texts
            .push(to_json(RelativePath::parse(MODPACK_JSON)?, &manifest)?);

        Ok(self.texts)
    }
}

fn to_json(
    path: RelativePath,
    value: &impl Serialize,
) -> Result<PackweaveTextFile, PackweaveError> {
    let json = serde_json::to_string_pretty(value).map_err(|source| PackweaveError::Serialize {
        path: path.clone(),
        source,
    })?;

    Ok(PackweaveTextFile {
        path,
        text: format!("{json}\n"),
    })
}
