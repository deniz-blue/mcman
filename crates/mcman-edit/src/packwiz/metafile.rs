use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::addons::{curseforge::CurseForgeAddon, download::DownloadAddon, AddonSource};
use mcman_modpack::packwiz::{
    PackwizCurseForgeDownload, PackwizCurseForgeMetafile, PackwizCurseForgeUpdate,
    PackwizCurseForgeUpdates, PackwizDownloadMode, PackwizHashFormat, PackwizMetafile,
    PackwizMetafileDownload, PackwizMetafileUpdate, PackwizModrinthUpdate,
};
use mcman_types::Side;
use toml_edit::{value, DocumentMut, Item, Value};

use crate::{
    addon_name, line_endings::with_line_endings_of, packwiz::index::invalid, Addition, EditError,
    ProjectVersion,
};

const PRISM_VERSION_NUMBER: &str = "x-prismlauncher-version-number";

pub fn checksums_of(release: &ProjectVersion) -> Result<Checksums, EditError> {
    let file = release.file.as_ref();
    let sha512 = file.and_then(|file| file.checksum(ChecksumAlgorithm::Sha512));
    let sha512 = sha512.unwrap_or_default().to_owned();

    Checksums::new(ChecksumAlgorithm::Sha512, sha512).map_err(invalid)
}

pub fn of_release(
    project: &str,
    title: &str,
    release: &ProjectVersion,
) -> Result<String, EditError> {
    let checksums = checksums_of(release)?;
    let file = release.file.as_ref().ok_or(EditError::Unsupported)?;
    let url = file.url.clone().unwrap_or_default();
    let mut metafile = PackwizMetafile::new(&file.path, url, &checksums);
    metafile.name = title.to_owned();
    metafile.update = Some(PackwizMetafileUpdate {
        modrinth: Some(PackwizModrinthUpdate {
            mod_id: project.to_owned(),
            version: release.id.clone(),
        }),
        curseforge: None,
    });

    toml::to_string_pretty(&metafile).map_err(invalid)
}

pub fn written(addition: &Addition) -> Result<String, EditError> {
    let file = addition.file.as_ref().ok_or(EditError::Unsupported)?;
    let download = file.download().ok_or(EditError::Unsupported)?;
    let name = addon_name(&addition.addon);
    let filename = download.path.clone();
    let side = addition.addon.meta.side.unwrap_or_default();
    let checksums = download.checksums.as_ref().ok_or(EditError::Unsupported)?;
    let (hash_format, hash) = checksums.strongest();

    if let Some(AddonSource::CurseForge(listed)) = &file.addon {
        return curseforge(name, filename, side, &download, listed);
    }
    let update = if let Some(AddonSource::Modrinth(listed)) = &file.addon {
        listed
            .version
            .as_ref()
            .map(|version| PackwizMetafileUpdate {
                modrinth: Some(PackwizModrinthUpdate {
                    mod_id: listed.id.clone(),
                    version: version.clone(),
                }),
                curseforge: None,
            })
    } else {
        None
    };
    let metafile = PackwizMetafile {
        name,
        filename,
        side,
        download: PackwizMetafileDownload {
            url: download.url.clone(),
            hash: hash.to_owned(),
            hash_format,
        },
        update,
        option: None,
    };

    toml::to_string_pretty(&metafile).map_err(invalid)
}

fn curseforge(
    name: String,
    filename: RelativePath,
    side: Side,
    download: &DownloadAddon,
    listed: &CurseForgeAddon,
) -> Result<String, EditError> {
    let (Some(project_id), Some(file_id)) = (listed.project_number(), listed.file_number()) else {
        return Err(EditError::Unsupported);
    };
    let sha1 = download
        .checksum(ChecksumAlgorithm::Sha1)
        .ok_or_else(|| EditError::Invalid(format!("CurseForge lists no sha1 for `{name}`")))?;
    let metafile = PackwizCurseForgeMetafile {
        name,
        filename,
        side,
        download: PackwizCurseForgeDownload {
            hash_format: PackwizHashFormat::Checksum(ChecksumAlgorithm::Sha1),
            hash: sha1.to_owned(),
            mode: PackwizDownloadMode::CurseForge,
        },
        update: PackwizCurseForgeUpdates {
            curseforge: PackwizCurseForgeUpdate {
                file_id,
                project_id,
            },
        },
        option: None,
    };

    toml::to_string_pretty(&metafile).map_err(invalid)
}

pub fn replace(item: &mut Item, new: &str) {
    match item.as_value_mut() {
        Some(old) => {
            let decor = old.decor().clone();
            *old = new.into();
            *old.decor_mut() = decor;
        }
        None => *item = value(new),
    }
}

pub fn with_side(text: &str, side: Side) -> Result<String, EditError> {
    let mut metafile: DocumentMut = text.parse().map_err(invalid)?;

    if metafile.contains_key("side") {
        replace(&mut metafile["side"], side.name());
    } else {
        insert_after_filename(&mut metafile, "side", side.name());
    }

    Ok(with_line_endings_of(text, metafile.to_string()))
}

fn insert_after_filename(metafile: &mut DocumentMut, key: &str, new: impl Into<Value>) {
    let keys: Vec<String> = metafile.iter().map(|(key, _)| key.to_owned()).collect();
    let after = keys.iter().position(|key| key == "filename");
    let rank = |name: &str| match keys.iter().position(|key| key == name) {
        Some(index) => 2 * index + 2,
        None => after.map_or(1, |index| 2 * index + 3),
    };

    metafile[key] = value(new);
    metafile.sort_values_by(|left, _, right, _| rank(left.get()).cmp(&rank(right.get())));
}

pub fn with_release(text: &str, release: &ProjectVersion) -> Result<String, EditError> {
    let mut metafile: DocumentMut = text.parse().map_err(invalid)?;
    let file = release.file.as_ref().ok_or(EditError::Unsupported)?;
    let url = file.url.as_deref().unwrap_or_default();
    let sha512 = file.checksum(ChecksumAlgorithm::Sha512).unwrap_or_default();

    replace(&mut metafile["filename"], &file.path.to_string());
    replace(&mut metafile["download"]["url"], url);
    replace(&mut metafile["download"]["hash-format"], "sha512");
    replace(&mut metafile["download"]["hash"], sha512);
    replace(&mut metafile["update"]["modrinth"]["version"], &release.id);
    if metafile.contains_key(PRISM_VERSION_NUMBER) {
        replace(&mut metafile[PRISM_VERSION_NUMBER], &release.number);
    }

    Ok(with_line_endings_of(text, metafile.to_string()))
}

pub fn with_pin(text: &str) -> Result<String, EditError> {
    let mut metafile: DocumentMut = text.parse().map_err(invalid)?;

    if !metafile.contains_key("pin") {
        insert_after_filename(&mut metafile, "pin", true);
    }

    Ok(with_line_endings_of(text, metafile.to_string()))
}

pub fn without_pin(text: &str) -> Result<String, EditError> {
    let mut metafile: DocumentMut = text.parse().map_err(invalid)?;
    metafile.remove("pin");

    Ok(with_line_endings_of(text, metafile.to_string()))
}
