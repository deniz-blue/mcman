use kdl::KdlValue;
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{Addon, AddonSource},
    lockfile::File,
};
use mcman_types::Side;
use serde_json::Value;

use crate::{
    addon_name, files::FilesByPath, EditError, Entry, EntryField, EntryId, FieldKind,
    InsertionPoint, Item, ProjectVersion,
};

mod curseforge;
mod json;
mod mrpack;
mod packweave;

pub use curseforge::CurseForgeDocument;
pub use mrpack::MrpackDocument;
pub use packweave::PackweaveDocument;

struct PackField {
    label: &'static str,
    key: &'static str,
    required: bool,
}

fn pack_fields(
    id: &EntryId,
    files: &FilesByPath,
    manifest: &str,
    fields: &[PackField],
) -> Vec<EntryField> {
    if *id != EntryId::of_the_pack() {
        return Vec::new();
    }
    let written: serde_json::Value = json::parsed(files, manifest).unwrap_or_default();

    fields
        .iter()
        .map(|field| EntryField {
            name: field.label.to_owned(),
            value: written[field.key].as_str().map(str::to_owned),
            default: None,
            kind: FieldKind::Text,
            required: field.required,
            is_argument: false,
        })
        .collect()
}

fn set_pack_field(
    files: &mut FilesByPath,
    manifest: &str,
    fields: &[PackField],
    name: &str,
    value: Option<&KdlValue>,
) -> Result<(), EditError> {
    let field = fields
        .iter()
        .find(|field| field.label == name)
        .ok_or(EditError::Unsupported)?;
    let text = match value {
        Some(KdlValue::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(KdlValue::Integer(number)) => Some(number.to_string()),
        _ if field.required => {
            return Err(EditError::Invalid(format!("a pack needs a {name}")));
        }
        _ => None,
    };

    json::change(files, manifest, |value| {
        let object = json::object(value, manifest)?;
        match text {
            Some(text) => object.insert(field.key.to_owned(), text.into()),
            None => object.shift_remove(field.key),
        };

        Ok(())
    })
}

fn file_entry(id: &str, shown_at: &str, side: Option<Side>) -> Entry {
    let (folder, name) = shown_at.rsplit_once('/').unwrap_or(("", shown_at));
    let mut entry = Entry::new(EntryId(id.to_owned()), name, Item::File);
    entry.folder = folder.to_owned();
    entry.meta.side = side;

    entry
}

fn is_override(entry: &Entry) -> bool {
    matches!(entry.item, Item::File) && entry.id.0 != joined(&entry.folder, &entry.name)
}

fn in_pack(files: &FilesByPath, id: &EntryId, is_an_override: bool) -> Vec<(&'static str, String)> {
    (is_an_override && files.contains_key(&id.0))
        .then(|| ("in pack", id.0.clone()))
        .into_iter()
        .collect()
}

pub(crate) fn file_name(name: &str) -> Result<&str, EditError> {
    let is_one = RelativePath::parse(name).is_ok()
        && !["", ".", ".."].contains(&name)
        && !name.contains(['/', '\\']);

    if is_one {
        Ok(name)
    } else {
        Err(EditError::Invalid(format!("`{name}` is not a file name")))
    }
}

pub(crate) fn release_file(release: &ProjectVersion) -> Result<(&File, String), EditError> {
    let file = release.file.as_ref();
    let name = file.map(|file| file.path.to_string()).unwrap_or_default();
    file_name(&name)?;

    Ok((file.ok_or(EditError::Unsupported)?, name))
}

pub(crate) fn check_project_is_new(
    entries: &[Entry],
    addon: &Addon,
    file: &File,
) -> Result<(), EditError> {
    let Some(AddonSource::Modrinth(listed)) = &file.addon else {
        return Ok(());
    };
    let sides: &[Side] = match addon.meta.side {
        Some(Side::Client) => &[Side::Client],
        Some(Side::Server) => &[Side::Server],
        Some(Side::Both) | None => &[Side::Client, Side::Server],
    };
    let is_there = sides
        .iter()
        .any(|side| Entry::modrinth_projects(entries, *side).contains(&listed.id));

    if is_there {
        Err(EditError::AlreadyExists(addon_name(addon)))
    } else {
        Ok(())
    }
}

fn is_same_path(written: &str, path: &str) -> bool {
    matches!(
        (RelativePath::parse(written), RelativePath::parse(path)),
        (Ok(written), Ok(path)) if written == path
    )
}

fn is_listed_at(listed: &Value, path: &str) -> bool {
    listed["path"]
        .as_str()
        .is_some_and(|written| is_same_path(written, path))
}

fn inside_the_pack(path: &str) -> Result<(), EditError> {
    RelativePath::parse(path)
        .map(|_| ())
        .map_err(|error| EditError::Invalid(error.to_string()))
}

pub(crate) fn folder_at(entries: &[Entry], place: &InsertionPoint) -> Result<String, EditError> {
    Ok(match place {
        InsertionPoint::Into(id) if id.0.is_empty() || *id == EntryId::of_the_pack() => {
            String::new()
        }
        InsertionPoint::Into(id) => id.0.trim_end_matches('/').to_owned(),
        InsertionPoint::Before(id) | InsertionPoint::After(id) => Entry::find(entries, id)
            .ok_or(EditError::NoSuchEntry)?
            .folder
            .clone(),
        InsertionPoint::InFolder(folder) => (*folder).to_owned(),
    })
}

pub(crate) fn joined(folder: &str, name: &str) -> String {
    match folder {
        "" => name.to_owned(),
        folder => format!("{folder}/{name}"),
    }
}
