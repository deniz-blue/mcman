use std::collections::BTreeMap;

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_modpack::packwiz::{PackwizIndex, PackwizPack, INDEX_TOML, PACK_TOML};
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

use crate::{
    packwiz::{PackwizContents, METAFILE_SUFFIX},
    EditError,
};

pub fn invalid(error: impl std::fmt::Display) -> EditError {
    EditError::Invalid(error.to_string())
}

fn text<'a>(
    files: &'a BTreeMap<String, PackwizContents>,
    path: &str,
) -> Result<&'a str, EditError> {
    match files.get(path) {
        Some(PackwizContents::Text(text)) => Ok(text),
        _ => Err(EditError::Invalid(format!("no `{path}`"))),
    }
}

pub fn check(files: &BTreeMap<String, PackwizContents>) -> Result<(), EditError> {
    let pack: PackwizPack = toml::from_str(text(files, PACK_TOML)?).map_err(invalid)?;

    if pack.index.file.to_string() != INDEX_TOML {
        return Err(EditError::Invalid(format!(
            "only a pack with `{INDEX_TOML}` beside `{PACK_TOML}` can be edited"
        )));
    }
    toml::from_str::<PackwizIndex>(text(files, INDEX_TOML)?).map_err(invalid)?;

    Ok(())
}

pub fn refresh(files: &mut BTreeMap<String, PackwizContents>) -> Result<(), EditError> {
    let mut index: DocumentMut = text(files, INDEX_TOML)?.parse().map_err(invalid)?;
    let format: ChecksumAlgorithm = index["hash-format"]
        .as_str()
        .and_then(ChecksumAlgorithm::named)
        .ok_or_else(|| EditError::Invalid("unknown index `hash-format`".to_owned()))?;
    let listed = relisted(&index, files, format)?;

    match listed.is_empty() {
        true => {
            index.remove("files");
        }
        false => {
            index.insert("files", Item::ArrayOfTables(listed));
        }
    }
    let index = index.to_string();
    let mut pack: DocumentMut = text(files, PACK_TOML)?.parse().map_err(invalid)?;
    pack["index"]["hash"] = value(format.digest(index.as_bytes()));

    files.insert(INDEX_TOML.to_owned(), PackwizContents::Text(index));
    files.insert(
        PACK_TOML.to_owned(),
        PackwizContents::Text(pack.to_string()),
    );

    Ok(())
}

fn relisted(
    index: &DocumentMut,
    files: &BTreeMap<String, PackwizContents>,
    format: ChecksumAlgorithm,
) -> Result<ArrayOfTables, EditError> {
    let held: BTreeMap<&str, &Table> = index
        .get("files")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flatten()
        .filter_map(|table| Some((table.get("file")?.as_str()?, table)))
        .collect();
    let mut listed = ArrayOfTables::new();

    for (path, contents) in files {
        if path == INDEX_TOML || path == PACK_TOML {
            continue;
        }
        let hash = match contents {
            PackwizContents::Text(text) => format.digest(text.as_bytes()),
            PackwizContents::Sha256(hash) => hash.clone(),
        };
        let mut table = match held.get(path.as_str()) {
            Some(table) => (*table).clone(),
            None => new_table(path),
        };
        match table.get_mut("hash").and_then(Item::as_value_mut) {
            Some(old) => *old = hash.into(),
            None => unreachable!("every listed table is given a hash"),
        }
        table.set_position(listed.len() as isize + 1);
        table.decor_mut().set_prefix("\n");
        listed.push(table);
    }

    Ok(listed)
}

fn new_table(path: &str) -> Table {
    let mut table = Table::new();
    table["file"] = value(path);
    table["hash"] = value("");

    if path.ends_with(METAFILE_SUFFIX) {
        table["metafile"] = value(true);
    }

    table
}
