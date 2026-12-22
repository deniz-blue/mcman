use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_modpack::packwiz::{
    PackwizMetafile, PackwizMetafileDownload, PackwizMetafileUpdate, PackwizModrinthUpdate,
};
use mcman_types::Side;
use toml_edit::{value, DocumentMut, Item};

use crate::{packwiz::index::invalid, EditError, NewAddon, Release};

pub fn written(addon: &NewAddon) -> Result<String, EditError> {
    let metafile = PackwizMetafile {
        name: addon.title.clone(),
        filename: RelativePath::parse(&addon.release.file_name).map_err(invalid)?,
        side: addon.side,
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

fn replace(item: &mut Item, new: &str) {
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
    let was_missing = !metafile.contains_key("side");
    replace(&mut metafile["side"], side.name());

    if was_missing {
        metafile.sort_values_by(|left, _, right, _| rank(left.get()).cmp(&rank(right.get())));
    }

    Ok(metafile.to_string())
}

fn rank(key: &str) -> usize {
    ["name", "filename", "side"]
        .iter()
        .position(|known| *known == key)
        .unwrap_or(3)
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

    Ok(metafile.to_string())
}
