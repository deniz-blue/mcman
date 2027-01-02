use std::collections::BTreeMap;

use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_modpack::packwiz::{PackwizIndex, PackwizPack, INDEX_TOML, PACK_TOML};
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

use crate::{
    line_endings::with_line_endings_of,
    packwiz::{metafile::replace, METAFILE_SUFFIX},
    EditError, FileContents, FileRewrite,
};

pub type TablesByPath = BTreeMap<RelativePath, Table>;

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

fn listed_path(table: &Table) -> Option<RelativePath> {
    RelativePath::parse(table.get("file")?.as_str()?).ok()
}

fn tables_by_path(index: &DocumentMut) -> BTreeMap<RelativePath, &Table> {
    index
        .get("files")
        .and_then(Item::as_array_of_tables)
        .into_iter()
        .flatten()
        .filter_map(|table| Some((listed_path(table)?, table)))
        .collect()
}

fn without_hashes(table: &Table) -> String {
    let mut table = table.clone();
    table.remove("hash");
    table.remove("hash-format");

    table.to_string()
}

pub fn rewritten_tables(change: &FileRewrite) -> Result<TablesByPath, EditError> {
    let parsed = |contents: &Option<FileContents>| {
        let text = contents.as_ref().and_then(FileContents::text);

        text.unwrap_or_default()
            .parse::<DocumentMut>()
            .map_err(invalid)
    };
    let (before, after) = (parsed(&change.before)?, parsed(&change.after)?);
    let before = tables_by_path(&before);

    Ok(tables_by_path(&after)
        .into_iter()
        .filter(|(path, table)| {
            before.get(path).map(|old| without_hashes(old)) != Some(without_hashes(table))
        })
        .map(|(path, table)| (path, table.clone()))
        .collect())
}

pub fn rename(
    files: &mut BTreeMap<String, FileContents>,
    from: &str,
    to: &str,
) -> Result<(), EditError> {
    let old_index = text(files, INDEX_TOML)?;
    let mut index: DocumentMut = old_index.parse().map_err(invalid)?;
    let from = RelativePath::parse(from).map_err(invalid)?;
    let Some(tables) = index
        .get_mut("files")
        .and_then(Item::as_array_of_tables_mut)
    else {
        return Ok(());
    };
    for table in tables.iter_mut() {
        if listed_path(table).as_ref() == Some(&from) {
            replace(&mut table["file"], to);
        }
    }
    let index = with_line_endings_of(old_index, index.to_string());
    files.insert(INDEX_TOML.to_owned(), FileContents::Text(index));

    Ok(())
}

pub fn refresh(
    files: &mut BTreeMap<String, FileContents>,
    rewritten: &TablesByPath,
) -> Result<(), EditError> {
    let old_index = text(files, INDEX_TOML)?;
    let mut index: DocumentMut = old_index.parse().map_err(invalid)?;
    let format: ChecksumAlgorithm = index["hash-format"]
        .as_str()
        .and_then(ChecksumAlgorithm::named)
        .ok_or_else(|| EditError::Invalid("unknown index `hash-format`".to_owned()))?;
    let listed = relisted(&index, rewritten, files, format)?;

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
    rewritten: &TablesByPath,
    files: &BTreeMap<String, FileContents>,
    format: ChecksumAlgorithm,
) -> Result<ArrayOfTables, EditError> {
    let held = tables_by_path(index);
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
        let mut table = RelativePath::parse(path)
            .ok()
            .and_then(|path| rewritten.get(&path).or_else(|| held.get(&path).copied()))
            .cloned()
            .unwrap_or_else(|| new_table(path));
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
