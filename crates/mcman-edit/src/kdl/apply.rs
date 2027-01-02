use kdl::{KdlEntry, KdlNode, KdlValue};
use mcman_kdl::{Errors, KdlMaybeRead, KdlNamedNode, KdlWrite, Position};
use mcman_model::{
    addons::{modrinth::looks_like_version_id, Addon, AddonMeta, AddonSource},
    manifest::{Directory, Include},
    version::exact_version,
};
use mcman_types::Side;

use crate::{
    entry_name,
    kdl::{
        describe,
        draft::{end_of, ManifestDraft},
        nodes, use_node, KdlPack,
    },
    Edit, EditError, Entry, EntryId, InsertionPoint, ProjectVersion, VersionChange,
};

pub fn apply(pack: &mut KdlPack, edit: &Edit) -> Result<Option<EntryId>, EditError> {
    let mut draft = ManifestDraft::of(pack)?;
    let mut updated = pack.updated.clone();
    let id = match edit {
        Edit::Add { place, addition } => {
            if let Some(number) = &addition.version_number {
                updated.insert(entry_name(&addition.addon.source), number.clone());
            }
            Some(add(&mut draft, pack, place, &addition.addon)?)
        }
        Edit::AddNode {
            place,
            node,
            fields,
        } => Some(add_node(&mut draft, place, node, fields)?),
        Edit::Remove { id } => {
            draft.remove_line(id)?;
            None
        }
        Edit::Move { id, place } => Some(draft.move_line(id, place)?),
        Edit::SetSide { id, side } => {
            let side = side.map(|side| KdlValue::String(side.name().to_owned()));
            draft.set_entry(id, AddonMeta::SIDE_PROPERTY, Position::Property, side)?;
            Some(id.clone())
        }
        Edit::SetField { id, name, value } => {
            draft.set_field(id, name, value.clone())?;
            Some(id.clone())
        }
        Edit::ChangeVersion { id, change } => {
            match change {
                VersionChange::Update(version) => {
                    if let Some(name) = rewrite_pin(&mut draft, id, version)? {
                        updated.insert(name, version.number.clone());
                    }
                }
                VersionChange::Pin(version) => {
                    let written = Some(version.id.as_str());
                    updated.remove(&write_version(&mut draft, id, written)?);
                }
                VersionChange::Unpin => {
                    updated.remove(&write_version(&mut draft, id, None)?);
                }
            }
            Some(id.clone())
        }
    };

    if matches!(edit, Edit::AddNode { .. }) {
        pack.set_text(draft.text, updated);
    } else {
        pack.set_checked_text(draft.text, updated)?;
    }

    Ok(id)
}

impl KdlPack {
    pub fn replace_source(&mut self, id: &EntryId, source: &AddonSource) -> Result<(), EditError> {
        let mut draft = ManifestDraft::of(self)?;
        let line = nodes::node(&draft.document, id)?;
        written_source(line)?;
        let after_the_name = end_of(line.name().span());
        let replaced: Vec<KdlEntry> = line
            .entries()
            .iter()
            .filter(|entry| !is_setting(entry))
            .cloned()
            .collect();
        for entry in replaced.iter().rev() {
            draft.remove_entry(entry)?;
        }
        let written: String = source
            .to_kdl(Addon::NODE_NAME)
            .entries()
            .iter()
            .map(|entry| format!(" {entry}"))
            .collect();
        draft.replace(after_the_name..after_the_name, &written)?;

        self.set_checked_text(draft.text, self.updated.clone())
    }
}

fn is_setting(entry: &KdlEntry) -> bool {
    entry
        .name()
        .is_some_and(|name| name.value().starts_with("meta:"))
}

fn add_node(
    draft: &mut ManifestDraft,
    place: &InsertionPoint,
    name: &str,
    fields: &[(String, KdlValue)],
) -> Result<EntryId, EditError> {
    let mut line = KdlNode::new(name);
    let is_written_with_a_block = name != Include::NODE_NAME
        && describe::of_the_file()
            .child(name)
            .is_some_and(|description| !description.children.is_empty());
    if is_written_with_a_block {
        add_block(&mut line);
    }
    let id = draft.put_line(place, &line.to_string())?;
    for (field, value) in fields {
        draft.set_field(&id, field, Some(value.clone()))?;
    }

    Ok(id)
}

fn add(
    draft: &mut ManifestDraft,
    pack: &KdlPack,
    place: &InsertionPoint,
    addon: &Addon,
) -> Result<EntryId, EditError> {
    let (mut place, new_folder) = match place {
        InsertionPoint::InFolder(folder) if !folder.is_empty() => {
            match directory_for(&pack.analysis.entries, folder, addon.meta.side) {
                Some(directory) => (InsertionPoint::Into(directory), None),
                None => (InsertionPoint::InFolder(""), Some(*folder)),
            }
        }
        place => (place.clone(), None),
    };
    let side = addon
        .meta
        .side
        .filter(|side| *side != pack.inherited_side(&place));
    if let Some(folder) = new_folder {
        let mut directory = KdlNode::new(Directory::NODE_NAME);
        directory.push(folder);
        add_block(&mut directory);
        place = InsertionPoint::Into(draft.put_line(&place, &directory.to_string())?);
    }

    draft.put_line(&place, &use_node(&addon.source, side).to_string())
}

fn add_block(line: &mut KdlNode) {
    line.ensure_children();
    if let Some(format) = line.format_mut() {
        format.before_children = " ".to_owned();
    }
}

fn directory_for(entries: &[Entry], folder: &str, side: Option<Side>) -> Option<EntryId> {
    let directories = Entry::directories_installing_to(entries, folder);
    let side_of = |directory: &Entry| Entry::effective_side(entries, &directory.id);
    let reaches_both = |directory: &&&Entry| matches!(side_of(directory), None | Some(Side::Both));
    let matches_side = |directory: &&&Entry| side_of(directory) == side;

    directories
        .iter()
        .find(reaches_both)
        .or_else(|| directories.iter().find(matches_side))
        .map(|directory| directory.id.clone())
}

fn written_source(line: &KdlNode) -> Result<AddonSource, EditError> {
    <Addon as KdlMaybeRead>::read(line, &mut Errors::default())
        .map(|addon| addon.source)
        .ok_or(EditError::Unsupported)
}

fn write_version(
    draft: &mut ManifestDraft,
    id: &EntryId,
    version: Option<&str>,
) -> Result<String, EditError> {
    let source = written_source(nodes::node(&draft.document, id)?)?;
    let property = source.version_entry().ok_or(EditError::Unsupported)?.name;
    let version = version.map(|version| KdlValue::String(version.to_owned()));
    draft.set_field(id, property, version)?;

    Ok(entry_name(&source))
}

fn rewrite_pin(
    draft: &mut ManifestDraft,
    id: &EntryId,
    release: &ProjectVersion,
) -> Result<Option<String>, EditError> {
    let source = written_source(nodes::node(&draft.document, id)?)?;
    let property = source.version_entry().ok_or(EditError::Unsupported)?.name;
    let Some(pin) = exact_version(source.version()) else {
        return Ok(Some(entry_name(&source)));
    };
    let version = if looks_like_version_id(pin) {
        &release.id
    } else {
        &release.number
    };
    let version = Some(KdlValue::String(version.clone()));
    draft.set_entry(id, property, Position::Property, version)?;

    Ok(None)
}
