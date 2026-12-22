use kdl::{KdlEntry, KdlNode};
use mcman_kdl::{KdlRead, KdlWrite};
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonSource},
    flat,
    manifest::Manifest,
    satisfies::LATEST,
};
use mcman_types::Side;
use miette::Diagnostic;

use crate::{
    kdl::{
        blocks, insert::insert, nodes, presence::inherited_side, properties::set_property, tree,
        KdlPack,
    },
    line_endings::with_line_endings_of,
    Edit, EditError, Entry, EntryId, NewAddon, Place, Release,
};

const SIDE: &str = "meta:side";
const VERSION: &str = "version";

pub fn check(text: &str) -> Result<(), String> {
    let manifest = Manifest::parse_from_str("mcman.kdl", text).map_err(|error| problems(&error))?;

    flat::from_manifest(&manifest)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn problems(error: &mcman_kdl::KdlParseError) -> String {
    let found: Vec<String> = error
        .related()
        .into_iter()
        .flatten()
        .map(ToString::to_string)
        .collect();

    match found.is_empty() {
        true => error.to_string(),
        false => format!("{error}: {}", found.join("; ")),
    }
}

pub fn apply(pack: &mut KdlPack, edit: &Edit) -> Result<Option<EntryId>, EditError> {
    let (text, id) = match edit {
        Edit::Add { place, addon } => {
            pack.updated
                .insert(addon.slug.clone(), addon.release.version_number.clone());
            with_added(&pack.text, place, addon)?
        }
        Edit::Remove { id } => (without(&pack.text, id)?, None),
        Edit::Move { id, place } => moved(&pack.text, id, place)?,
        Edit::SetSide { id, side } => {
            let side = side.map(|side| side.name());
            (with_property(&pack.text, id, SIDE, side)?, Some(id.clone()))
        }
        Edit::SetVersion { id, release } => return set_version(pack, id, release),
    };

    let text = with_line_endings_of(&pack.text, text);
    check(&text).map_err(EditError::Invalid)?;
    pack.text = text;

    Ok(id)
}

fn with_added(
    text: &str,
    place: &Place,
    addon: &NewAddon,
) -> Result<(String, Option<EntryId>), EditError> {
    let source = AddonSource::Modrinth(ModrinthAddon {
        id: addon.slug.clone(),
        version: addon.channel.clone(),
        loader: addon.loader.clone(),
        files: Vec::new(),
    });
    let (place, is_new_directory) = match place {
        Place::End => match directory_for(text, addon) {
            Some(directory) => (Place::Into(directory), false),
            None => (Place::End, true),
        },
        place => (place.clone(), false),
    };
    let mut node = source.to_kdl("use");
    if let Some(side) = addon
        .side
        .filter(|side| *side != inherited_side(text, &place))
    {
        node.push(KdlEntry::new_prop(SIDE, side.name()));
    }
    let line = node.to_string();
    let line = line.trim();
    let block = match is_new_directory {
        true => {
            let (folder, indent) = (addon.folder, blocks::indent_unit(text));
            format!("dir {folder} {{\n{indent}{line}\n}}")
        }
        false => line.to_owned(),
    };
    let (text, mut id) = insert(text, &place, &block, "")?;

    if is_new_directory {
        let mut indices = nodes::indices(&id)?;
        indices.push(0);
        id = nodes::id_of(&indices);
    }

    Ok((text, Some(id)))
}

fn directory_for(text: &str, addon: &NewAddon) -> Option<EntryId> {
    let entries = tree::entries(text, &Default::default());
    let directories = Entry::directories_installing_to(&entries, addon.folder);
    let side_of = |directory: &Entry| directory.side.own.or(directory.side.inherited);
    let reaches_both = |directory: &&&Entry| matches!(side_of(directory), None | Some(Side::Both));
    let matches_side = |directory: &&&Entry| side_of(directory) == addon.side;

    directories
        .iter()
        .find(reaches_both)
        .or_else(|| directories.iter().find(matches_side))
        .map(|directory| directory.id.clone())
}

fn without(text: &str, id: &EntryId) -> Result<String, EditError> {
    let document = nodes::document(text)?;
    let lines = blocks::block(text, nodes::node(&document, id)?)?;

    Ok(format!("{}{}", &text[..lines.start], &text[lines.end..]))
}

fn moved(text: &str, id: &EntryId, place: &Place) -> Result<(String, Option<EntryId>), EditError> {
    let document = nodes::document(text)?;
    let node = nodes::node(&document, id)?;
    let lines = blocks::block(text, node)?;
    let indent = blocks::indent_of(text, nodes::start(node));
    let place = after_removal(place, id)?;
    let remaining = format!("{}{}", &text[..lines.start], &text[lines.end..]);
    let (text, id) = insert(&remaining, &place, &text[lines], indent)?;

    Ok((text, Some(id)))
}

fn after_removal(place: &Place, removed: &EntryId) -> Result<Place, EditError> {
    let removed = nodes::indices(removed)?;
    let shifted = |id: &EntryId| -> Result<EntryId, EditError> {
        let mut target = nodes::indices(id)?;

        if target.starts_with(&removed) {
            return Err(EditError::IntoItself);
        }

        let level = removed.len() - 1;
        if target.len() > level
            && target[..level] == removed[..level]
            && target[level] > removed[level]
        {
            target[level] -= 1;
        }

        Ok(nodes::id_of(&target))
    };

    Ok(match place {
        Place::Into(id) => Place::Into(shifted(id)?),
        Place::After(id) => Place::After(shifted(id)?),
        Place::End => Place::End,
    })
}

fn with_property(
    text: &str,
    id: &EntryId,
    name: &str,
    value: Option<&str>,
) -> Result<String, EditError> {
    let document = nodes::document(text)?;

    Ok(set_property(text, nodes::node(&document, id)?, name, value))
}

fn set_version(
    pack: &mut KdlPack,
    id: &EntryId,
    release: &Release,
) -> Result<Option<EntryId>, EditError> {
    let document = nodes::document(&pack.text)?;
    let node: &KdlNode = nodes::node(&document, id)?;
    let project = nodes::argument(node, 1)
        .or_else(|| nodes::property(node, "id"))
        .ok_or(EditError::Unsupported)?;

    match exact_pin(node) {
        Some(pin) => {
            let value = match looks_like_version_id(pin) {
                true => &release.version_id,
                false => &release.version_number,
            };
            let text = set_property(&pack.text, node, VERSION, Some(value));
            check(&text).map_err(EditError::Invalid)?;
            pack.text = text;
        }
        None => {
            pack.updated
                .insert(project.to_owned(), release.version_number.clone());
        }
    }

    Ok(Some(id.clone()))
}

pub fn exact_pin(node: &KdlNode) -> Option<&str> {
    nodes::property(node, VERSION).filter(|pin| ![LATEST, "beta", "alpha"].contains(pin))
}

fn looks_like_version_id(pin: &str) -> bool {
    pin.len() == 8
        && pin.chars().all(|c| c.is_ascii_alphanumeric())
        && pin.chars().any(|c| c.is_ascii_alphabetic())
}
