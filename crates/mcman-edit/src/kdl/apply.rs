use kdl::{KdlNode, KdlValue};
use mcman_kdl::{Errors, KdlMaybeRead, KdlNamedNode, KdlWrite};
use mcman_model::{
    addons::{
        modrinth::looks_like_version_id, version_request::VersionRequest, Addon, AddonMeta,
        AddonSource,
    },
    manifest::{Directory, Manifest},
};
use mcman_types::Side;

use crate::{
    entry_name, introduced_problems,
    kdl::{
        blocks, describe, field_edit::with_field, insert::insert, nodes, presence::inherited_side,
        problems, properties::set_property, tree, KdlPack,
    },
    line_endings::with_line_endings_of,
    Edit, EditError, Entry, EntryId, FieldValue, NewAddon, Place, Release,
};

pub fn check(before: &str, after: &str) -> Result<(), String> {
    let messages = |text: &str| -> Vec<String> {
        problems::of(&Manifest::read_text(text))
            .into_iter()
            .map(|problem| problem.message)
            .collect()
    };
    let introduced = introduced_problems(messages(before), messages(after));

    match introduced.is_empty() {
        true => Ok(()),
        false => Err(introduced.join("; ")),
    }
}

pub fn apply(pack: &mut KdlPack, edit: &Edit) -> Result<Option<EntryId>, EditError> {
    let (text, id) = match edit {
        Edit::Add { place, addon } => {
            if let Some(version) = &addon.version {
                pack.updated.insert(addon.name.clone(), version.clone());
            }
            with_added(&pack.text, place, addon)?
        }
        Edit::AddNode {
            place,
            node,
            fields,
        } => with_node(&pack.text, place, node, fields)?,
        Edit::Remove { id } => (without(&pack.text, id)?, None),
        Edit::Move { id, place } => moved(&pack.text, id, place)?,
        Edit::SetSide { id, side } => {
            let side = side.map(|side| side.name());
            let side = side.map(|side| KdlValue::String(side.to_owned()));

            (
                with_property(&pack.text, id, AddonMeta::SIDE_PROPERTY, side)?,
                Some(id.clone()),
            )
        }
        Edit::SetField { id, name, value } => {
            let value = value.as_ref().map(written_value);

            (with_field(&pack.text, id, name, value)?, Some(id.clone()))
        }
        Edit::SetVersion { id, release } => return set_version(pack, id, release),
        Edit::ClearVersion { id } => (with_version(pack, id, None)?, Some(id.clone())),
        Edit::Pin { id, release } => {
            let text = with_version(pack, id, Some(&release.version_id))?;

            (text, Some(id.clone()))
        }
    };

    let text = with_line_endings_of(&pack.text, text);
    let is_unfinished = matches!(edit, Edit::AddNode { .. });
    if !is_unfinished {
        check(&pack.text, &text).map_err(EditError::Invalid)?;
    }
    pack.text = text;

    Ok(id)
}

pub fn replace_source(
    pack: &mut KdlPack,
    id: &EntryId,
    source: &AddonSource,
) -> Result<(), EditError> {
    let document = nodes::document(&pack.text)?;
    let node = nodes::node(&document, id)?;
    written_source(node)?;
    let end = node
        .entries()
        .last()
        .map(|entry| entry.span().offset() + entry.span().len())
        .ok_or(EditError::Unsupported)?;
    let settings: String = node
        .entries()
        .iter()
        .filter(|entry| {
            entry
                .name()
                .is_some_and(|name| name.value().starts_with("meta:"))
        })
        .map(|entry| {
            let span = entry.span();
            format!(" {}", &pack.text[span.offset()..span.offset() + span.len()])
        })
        .collect();
    let written = source.to_kdl(Addon::NODE_NAME).to_string();
    let start = nodes::start(node);
    let text = format!(
        "{}{}{settings}{}",
        &pack.text[..start],
        written.trim(),
        &pack.text[end..]
    );
    check(&pack.text, &text).map_err(EditError::Invalid)?;
    pack.text = text;

    Ok(())
}

fn written_value(value: &FieldValue) -> KdlValue {
    match value {
        FieldValue::Text(text) => KdlValue::String(text.clone()),
        FieldValue::Number(number) => KdlValue::Integer(*number),
        FieldValue::YesOrNo(yes) => KdlValue::Bool(*yes),
    }
}

fn with_node(
    text: &str,
    place: &Place,
    node: &str,
    fields: &[(String, FieldValue)],
) -> Result<(String, Option<EntryId>), EditError> {
    let takes_children = describe::of_the_file()
        .child(node)
        .is_some_and(|description| !description.children.is_empty());
    let block = match takes_children {
        true => format!("{node} {{\n}}"),
        false => node.to_owned(),
    };
    let (mut text, id) = insert(text, place, &block, "")?;

    for (name, value) in fields {
        text = with_field(&text, &id, name, Some(written_value(value)))?;
    }

    Ok((text, Some(id)))
}

fn with_added(
    text: &str,
    place: &Place,
    addon: &NewAddon,
) -> Result<(String, Option<EntryId>), EditError> {
    let (place, is_new_directory) = match place {
        Place::End if !addon.folder.is_empty() => match directory_for(text, addon) {
            Some(directory) => (Place::Into(directory), false),
            None => (Place::End, true),
        },
        place => (place.clone(), false),
    };
    let mut node = addon.source.to_kdl(Addon::NODE_NAME);
    let side = addon
        .side
        .filter(|side| *side != inherited_side(text, &place));
    AddonMeta {
        side,
        ..AddonMeta::default()
    }
    .write(&mut node);
    let line = node.to_string();
    let line = line.trim();
    let block = match is_new_directory {
        true => {
            let (folder, indent) = (addon.folder, blocks::indent_unit(text));
            let dir = Directory::NODE_NAME;

            format!("{dir} {folder} {{\n{indent}{line}\n}}")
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
    let text = &blocks::opened_around(text, id)?;
    let document = nodes::document(text)?;
    let lines = blocks::block(text, nodes::node(&document, id)?)?;

    Ok(format!("{}{}", &text[..lines.start], &text[lines.end..]))
}

fn moved(text: &str, id: &EntryId, place: &Place) -> Result<(String, Option<EntryId>), EditError> {
    let text = &blocks::opened_around(text, id)?;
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
        Place::Before(id) => Place::Before(shifted(id)?),
        Place::After(id) => Place::After(shifted(id)?),
        Place::End => Place::End,
    })
}

fn with_property(
    text: &str,
    id: &EntryId,
    name: &str,
    value: Option<KdlValue>,
) -> Result<String, EditError> {
    let document = nodes::document(text)?;

    Ok(set_property(text, nodes::node(&document, id)?, name, value))
}

fn written_source(node: &KdlNode) -> Result<AddonSource, EditError> {
    <Addon as KdlMaybeRead>::read(node, &mut Errors::default())
        .map(|addon| addon.source)
        .ok_or(EditError::Unsupported)
}

fn with_version(
    pack: &mut KdlPack,
    id: &EntryId,
    version: Option<&str>,
) -> Result<String, EditError> {
    let document = nodes::document(&pack.text)?;
    let node = nodes::node(&document, id)?;
    let source = written_source(node)?;
    let property = source.version_entry().ok_or(EditError::Unsupported)?.name;
    pack.updated.remove(&entry_name(&source));

    let version = version.map(|version| KdlValue::String(version.to_owned()));

    Ok(set_property(&pack.text, node, property, version))
}

fn set_version(
    pack: &mut KdlPack,
    id: &EntryId,
    release: &Release,
) -> Result<Option<EntryId>, EditError> {
    let document = nodes::document(&pack.text)?;
    let node: &KdlNode = nodes::node(&document, id)?;
    let source = written_source(node)?;
    let property = source.version_entry().ok_or(EditError::Unsupported)?.name;

    match VersionRequest::of(source.version()).exact() {
        Some(pin) => {
            let value = match looks_like_version_id(pin) {
                true => &release.version_id,
                false => &release.version_number,
            };
            let value = KdlValue::String(value.clone());
            let text = set_property(&pack.text, node, property, Some(value));
            check(&pack.text, &text).map_err(EditError::Invalid)?;
            pack.text = text;
        }
        None => {
            pack.updated
                .insert(entry_name(&source), release.version_number.clone());
        }
    }

    Ok(Some(id.clone()))
}
