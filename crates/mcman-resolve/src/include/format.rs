use std::io::{Read, Seek};

use mcman_io::{fs::FsError, location::Location};
use mcman_model::manifest::PackFormat;
use mcman_modpack::{
    kind::ModpackKind,
    packweave::{PackweaveManifest, MODPACK_JSON},
    packwiz::PackwizPackReader,
};

use crate::error::ProviderError;

pub(super) fn format_of(
    named: &str,
    pack: &Location,
    mut contents: impl Read + Seek,
) -> Result<PackFormat, ProviderError> {
    let not_a_modpack = || ProviderError::NotAModpack {
        name: named.to_owned(),
    };
    if let Some(kinds) = ModpackKind::all_in_zip(&mut contents) {
        return match kinds.as_slice() {
            [kind] => Ok(kind.format()),
            [] => Err(not_a_modpack()),
            _ => Err(ProviderError::TwoPackFormats {
                name: named.to_owned(),
            }),
        };
    }

    let mut bytes = Vec::new();
    contents
        .rewind()
        .and_then(|()| contents.read_to_end(&mut bytes))
        .map_err(FsError::wrap("could not read", named))?;
    let file_name = pack.to_string();

    if file_name.ends_with(MODPACK_JSON)
        || serde_json::from_slice::<PackweaveManifest>(&bytes).is_ok()
    {
        Ok(PackFormat::Packweave)
    } else if file_name.ends_with(".toml") || PackwizPackReader::parse(pack.clone(), &bytes).is_ok()
    {
        Ok(PackFormat::Packwiz)
    } else {
        Err(not_a_modpack())
    }
}
