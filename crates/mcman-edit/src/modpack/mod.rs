use mcman_io::relative_path::RelativePath;
use mcman_kdl::KdlNamedNode;
use mcman_model::addons::{Addon, AddonKind};
use mcman_types::Side;

use crate::{files::FilesByPath, EditError};
use crate::{
    Entry, EntryId, EntryKind, EntrySource, Field, FieldKind, FieldValue, Listing, NewAddon,
    PackHeader, Place, Setting,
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

fn pack_entry_of(header: &PackHeader, manifest: &serde_json::Value, fields: &[PackField]) -> Entry {
    let mut entry = Entry::new(EntryId::of_the_pack(), EntryKind::Pack, header.name.clone());
    entry.takes = vec![Addon::NODE_NAME];
    entry.details = header.version_details();
    entry.fields = fields
        .iter()
        .map(|field| Field {
            name: field.label.to_owned(),
            value: manifest[field.key].as_str().map(str::to_owned),
            default: None,
            kind: FieldKind::Text,
            required: field.required,
            is_argument: false,
        })
        .collect();

    entry
}

fn set_pack_field(
    files: &mut FilesByPath,
    manifest: &str,
    fields: &[PackField],
    name: &str,
    value: Option<&FieldValue>,
) -> Result<(), EditError> {
    let field = fields
        .iter()
        .find(|field| field.label == name)
        .ok_or(EditError::Unsupported)?;
    let text = match value {
        Some(FieldValue::Text(text)) if !text.is_empty() => Some(text.clone()),
        Some(FieldValue::Number(number)) => Some(number.to_string()),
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
    let mut entry = Entry::new(EntryId(id.to_owned()), EntryKind::File, name);
    entry.folder = folder.to_owned();
    entry.source = Some(EntrySource::Addon(AddonKind::File));
    entry.node = Addon::NODE_NAME;
    entry.side = Setting {
        own: side,
        inherited: None,
    };
    if id != shown_at {
        entry.details = vec![("in pack", id.to_owned())];
    }

    entry
}

pub(crate) fn file_name(name: &str) -> Result<&str, EditError> {
    let is_one = RelativePath::parse(name).is_ok()
        && !["", ".", ".."].contains(&name)
        && !name.contains(['/', '\\']);

    match is_one {
        true => Ok(name),
        false => Err(EditError::Invalid(format!("`{name}` is not a file name"))),
    }
}

pub(crate) fn check_project_is_new(entries: &[Entry], addon: &NewAddon) -> Result<(), EditError> {
    let listing = addon.download.as_ref().map(|download| &download.listing);
    let Some(Listing::Modrinth { project, .. }) = listing else {
        return Ok(());
    };
    let sides: &[Side] = match addon.side {
        Some(Side::Client) => &[Side::Client],
        Some(Side::Server) => &[Side::Server],
        Some(Side::Both) | None => &[Side::Client, Side::Server],
    };
    let is_there = sides
        .iter()
        .any(|side| Entry::modrinth_projects(entries, *side).contains(project));

    match is_there {
        true => Err(EditError::AlreadyExists(addon.title.clone())),
        false => Ok(()),
    }
}

fn inside_the_pack(path: &str) -> Result<(), EditError> {
    RelativePath::parse(path)
        .map(|_| ())
        .map_err(|error| EditError::Invalid(error.to_string()))
}

pub(crate) fn folder_at(entries: &[Entry], place: &Place) -> Result<String, EditError> {
    Ok(match place {
        Place::Into(id) if id.0.is_empty() || *id == EntryId::of_the_pack() => String::new(),
        Place::Into(id) => id.0.trim_end_matches('/').to_owned(),
        Place::Before(id) | Place::After(id) => {
            Entry::find(entries, id)
                .ok_or(EditError::NoSuchEntry)?
                .folder
        }
        Place::End => String::new(),
    })
}

pub(crate) fn joined(folder: &str, name: &str) -> String {
    match folder {
        "" => name.to_owned(),
        folder => format!("{folder}/{name}"),
    }
}
