use std::collections::{BTreeMap, BTreeSet};

use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_types::Side;
use serde::Serialize;

use crate::{
    files_by_install_path::{FilesByInstallPath, Insertion, PackedFile},
    packwiz::{
        error::PackwizError,
        metafile::PackwizListedMetafile,
        pack::{
            PackwizFile, PackwizIndex, PackwizIndexReference, PackwizPack, INDEX_TOML,
            PACKWIZ_IGNORE, PACK_FORMAT, PACK_TOML,
        },
    },
};

pub const HASH_FORMAT: ChecksumAlgorithm = ChecksumAlgorithm::Sha256;

const METAFILE_EXTENSION: &str = "pw.toml";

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
    installed: FilesByInstallPath,
    metafile_paths: BTreeSet<RelativePath>,
    kept_out_of_index: BTreeSet<RelativePath>,
}

impl PackwizPackBuilder {
    pub fn add_file(
        &mut self,
        path: RelativePath,
        hash: String,
        preserve: bool,
    ) -> Result<Insertion, PackwizError> {
        let file = PackedFile {
            hash: hash.clone(),
            side: Side::Both,
            keeps_player_edits: preserve,
        };
        let insertion = self.installed.insert(&path, file)?;

        if insertion == Insertion::Added {
            self.indexed.push(PackwizFile {
                file: path,
                hash,
                metafile: false,
                preserve,
            });
        }

        Ok(insertion)
    }

    pub fn add_metafile(
        &mut self,
        destination: &RelativePath,
        preferred_name: Option<&str>,
        metafile: &PackwizListedMetafile,
        preserve: bool,
    ) -> Result<(), PackwizError> {
        let (hash, side) = match metafile {
            PackwizListedMetafile::ByUrl(metafile) => (&metafile.download.hash, metafile.side),
            PackwizListedMetafile::OnCurseForge(metafile) => {
                (&metafile.download.hash, metafile.side)
            }
        };
        let file = PackedFile {
            hash: hash.clone(),
            side,
            keeps_player_edits: preserve,
        };
        if self.installed.insert_for_another_side(destination, file)? == Insertion::AlreadyThere {
            return Ok(());
        }

        let path = self.metafile_path(destination, preferred_name)?;
        self.metafile_paths.insert(path.clone());
        let text = match metafile {
            PackwizListedMetafile::ByUrl(metafile) => to_toml(path, metafile),
            PackwizListedMetafile::OnCurseForge(metafile) => to_toml(path, metafile),
        }?;

        self.indexed.push(PackwizFile {
            file: text.path.clone(),
            hash: HASH_FORMAT.digest(text.text.as_bytes()),
            metafile: true,
            preserve,
        });
        self.texts.push(text);

        Ok(())
    }

    fn metafile_path(
        &self,
        destination: &RelativePath,
        preferred_name: Option<&str>,
    ) -> Result<RelativePath, PackwizError> {
        let directory = destination.parent().unwrap_or_default();
        let preferred = preferred_name
            .map(|name| RelativePath::parse(&format!("{name}.{METAFILE_EXTENSION}")))
            .transpose()?
            .map(|name| directory.join(&name));
        let after_stem = destination.with_extension(METAFILE_EXTENSION);

        if let Some(free) = preferred
            .into_iter()
            .chain([after_stem])
            .find(|path| !self.metafile_paths.contains(path))
        {
            return Ok(free);
        }

        let file_name = destination.file_name().unwrap_or_default();
        let after_file_name = RelativePath::parse(&format!("{file_name}.{METAFILE_EXTENSION}"))?;

        Ok(directory.join(&after_file_name))
    }

    pub fn keep_out_of_index(&mut self, path: RelativePath) {
        self.kept_out_of_index.insert(path);
    }

    pub fn metafiles_missing_from(&self, unsup_toml: &str) -> Result<Vec<String>, toml::de::Error> {
        let unsup: toml::Table = toml::from_str(unsup_toml)?;
        let named = unsup.get("metafile").and_then(toml::Value::as_table);

        Ok(named
            .into_iter()
            .flat_map(toml::Table::keys)
            .filter(|name| {
                !self
                    .metafile_paths
                    .iter()
                    .any(|path| match name.strip_prefix('/') {
                        Some(exact) => path.to_string() == exact,
                        None => path.file_name() == Some(&format!("{name}.{METAFILE_EXTENSION}")),
                    })
            })
            .cloned()
            .collect())
    }

    pub fn finish(
        mut self,
        header: PackwizPackHeader,
    ) -> Result<Vec<PackwizTextFile>, PackwizError> {
        // packwiz sorts the index by the whole path as one string: `a-b/x` comes before `a/x`.
        self.indexed
            .sort_by_cached_key(|file| file.file.to_string());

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

        if !self.kept_out_of_index.is_empty() {
            let text = self
                .kept_out_of_index
                .iter()
                .map(|path| format!("{path}\n"))
                .collect();
            self.texts.push(PackwizTextFile {
                path: RelativePath::parse(PACKWIZ_IGNORE)?,
                text,
            });
        }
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
