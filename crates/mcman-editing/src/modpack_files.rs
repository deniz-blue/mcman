use std::{collections::BTreeMap, path::Path};

use mcman_edit::FileContents;
use mcman_io::folder_or_zip::FolderOrZip;
use mcman_modpack::kind::ModpackKind;
use miette::{Context, IntoDiagnostic, Result};

pub(super) fn contents_of(
    source: &mut FolderOrZip,
    name: &str,
    as_text: bool,
) -> Result<FileContents> {
    Ok(if as_text {
        let text = String::from_utf8(source.read(name)?)
            .into_diagnostic()
            .wrap_err_with(|| format!("could not read `{name}`"))?;

        FileContents::Text(text)
    } else {
        FileContents::Digest(source.digest(name)?)
    })
}

pub(super) fn read_files(
    source: &mut FolderOrZip,
    names: Vec<String>,
    is_text: impl Fn(&str) -> bool,
) -> Result<BTreeMap<String, FileContents>> {
    names
        .into_iter()
        .map(|name| {
            let contents = contents_of(source, &name, is_text(&name))?;

            Ok((name, contents))
        })
        .collect()
}

pub(super) fn read_pack(kind: ModpackKind, path: &Path) -> Result<BTreeMap<String, FileContents>> {
    let mut source = FolderOrZip::open(path)?;
    let names = match &source {
        FolderOrZip::Folder(folder) => kind.files_of_unpacked(folder)?,
        FolderOrZip::Zip(_, zip) => zip
            .file_names()
            .filter(|name| !name.ends_with('/'))
            .map(str::to_owned)
            .collect(),
    };

    read_files(&mut source, names, |name| kind.reads_as_text(name))
}
