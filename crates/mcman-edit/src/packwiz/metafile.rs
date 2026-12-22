use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_modpack::packwiz::{
    PackwizMetafile, PackwizMetafileDownload, PackwizMetafileUpdate, PackwizModrinthUpdate,
};
use mcman_types::Side;
use toml_edit::{value, DocumentMut, Item};

use crate::{
    line_endings::with_line_endings_of, packwiz::index::invalid, EditError, NewAddon, Release,
};

pub fn written(addon: &NewAddon) -> Result<String, EditError> {
    let metafile = PackwizMetafile {
        name: addon.title.clone(),
        filename: RelativePath::parse(&addon.release.file_name).map_err(invalid)?,
        side: addon.side.unwrap_or_default(),
        download: PackwizMetafileDownload {
            url: addon.release.url.clone(),
            hash: addon.release.sha512.clone(),
            hash_format: ChecksumAlgorithm::Sha512,
        },
        update: Some(PackwizMetafileUpdate {
            modrinth: Some(PackwizModrinthUpdate {
                mod_id: addon.project_id.clone(),
                version: addon.release.version_id.clone(),
            }),
        }),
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

    match metafile.contains_key("side") {
        true => replace(&mut metafile["side"], side.name()),
        false => insert_after_filename(&mut metafile, "side", side.name()),
    }

    Ok(with_line_endings_of(text, metafile.to_string()))
}

fn insert_after_filename(metafile: &mut DocumentMut, key: &str, new: &str) {
    let keys: Vec<String> = metafile.iter().map(|(key, _)| key.to_owned()).collect();
    let after = keys.iter().position(|key| key == "filename");
    let rank = |name: &str| match keys.iter().position(|key| key == name) {
        Some(index) => 2 * index + 2,
        None => after.map_or(1, |index| 2 * index + 3),
    };

    metafile[key] = value(new);
    metafile.sort_values_by(|left, _, right, _| rank(left.get()).cmp(&rank(right.get())));
}

pub fn with_release(text: &str, release: &Release) -> Result<String, EditError> {
    let mut metafile: DocumentMut = text.parse().map_err(invalid)?;

    replace(&mut metafile["filename"], &release.file_name);
    replace(&mut metafile["download"]["url"], &release.url);
    replace(&mut metafile["download"]["hash-format"], "sha512");
    replace(&mut metafile["download"]["hash"], &release.sha512);
    replace(
        &mut metafile["update"]["modrinth"]["version"],
        &release.version_id,
    );

    Ok(with_line_endings_of(text, metafile.to_string()))
}
