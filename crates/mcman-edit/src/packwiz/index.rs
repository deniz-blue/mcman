use std::collections::BTreeMap;

use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_modpack::packwiz::{PackwizIndex, PackwizPack, INDEX_TOML, PACK_TOML};
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

use crate::{
    line_endings::with_line_endings_of,
    packwiz::{metafile::replace, METAFILE_SUFFIX},
    EditError, FileContents,
};

pub fn invalid(error: impl std::fmt::Display) -> EditError {
    EditError::Invalid(error.to_string())
}

fn text<'a>(files: &'a BTreeMap<String, FileContents>, path: &str) -> Result<&'a str, EditError> {
    match files.get(path).and_then(FileContents::text) {
        Some(text) => Ok(text),
        None => Err(EditError::Invalid(format!("no `{path}`"))),
    }
}

fn parsed<T: serde::de::DeserializeOwned>(
    files: &BTreeMap<String, FileContents>,
    path: &str,
) -> Result<T, EditError> {
    toml::from_str(text(files, path)?)
        .map_err(|error| EditError::Invalid(format!("`{path}`: {error}")))
}

pub fn check(files: &BTreeMap<String, FileContents>) -> Result<(), EditError> {
    let pack: PackwizPack = parsed(files, PACK_TOML)?;

    if pack.index.file.to_string() != INDEX_TOML {
        return Err(EditError::Invalid(format!(
            "only a pack with `{INDEX_TOML}` beside `{PACK_TOML}` can be edited"
        )));
    }
    parsed::<PackwizIndex>(files, INDEX_TOML)?;

    Ok(())
}

pub fn refresh(files: &mut BTreeMap<String, FileContents>) -> Result<(), EditError> {
    let old_index = text(files, INDEX_TOML)?;
    let mut index: DocumentMut = old_index.parse().map_err(invalid)?;
    let format: ChecksumAlgorithm = index["hash-format"]
        .as_str()
        .and_then(ChecksumAlgorithm::named)
        .ok_or_else(|| EditError::Invalid("unknown index `hash-format`".to_owned()))?;
    let listed = relisted(&index, files, format)?;

    if listed.is_empty() {
        index.remove("files");
    } else {
        index.insert("files", Item::ArrayOfTables(listed));
    }
    let index = with_line_endings_of(old_index, index.to_string());
    let old_pack = text(files, PACK_TOML)?;
    let mut pack: DocumentMut = old_pack.parse().map_err(invalid)?;
    replace(&mut pack["index"]["hash"], &format.digest(index.as_bytes()));

    let pack = with_line_endings_of(old_pack, pack.to_string());
    files.insert(INDEX_TOML.to_owned(), FileContents::Text(index));
    files.insert(PACK_TOML.to_owned(), FileContents::Text(pack));

    Ok(())
}

fn relisted(
    index: &DocumentMut,
    files: &BTreeMap<String, FileContents>,
    format: ChecksumAlgorithm,
) -> Result<ArrayOfTables, EditError> {
    let held: BTreeMap<RelativePath, &Table> = index
        .get("files")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flatten()
        .filter_map(|table| {
            let file = RelativePath::parse(table.get("file")?.as_str()?).ok()?;

            Some((file, table))
        })
        .collect();
    let mut listed = ArrayOfTables::new();

    for (path, contents) in files {
        if path == INDEX_TOML || path == PACK_TOML {
            continue;
        }
        let hash = match contents {
            FileContents::Text(text) => format.digest(text.as_bytes()),
            FileContents::Digest(hash) => hash.clone(),
            FileContents::Download { .. } => return Err(EditError::Unsupported),
        };
        let mut table = match RelativePath::parse(path)
            .ok()
            .and_then(|path| held.get(&path))
        {
            Some(table) => (*table).clone(),
            None => new_table(path),
        };
        table.remove("hash-format");
        replace(&mut table["hash"], &hash);
        table.set_position(listed.len() as isize + 1);
        listed.push(table);
    }

    Ok(listed)
}

fn new_table(path: &str) -> Table {
    let mut table = Table::new();
    table.decor_mut().set_prefix("\n");
    table["file"] = value(path);
    table["hash"] = value("");

    if path.ends_with(METAFILE_SUFFIX) {
        table["metafile"] = value(true);
    }

    table
}
