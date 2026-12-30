use kdl::{KdlEntry, KdlNode, KdlValue};
use mcman_kdl::{Errors, KdlMaybeRead, KdlNamedNode, KdlWrite};
use mcman_model::{
    addons::{modrinth::looks_like_version_id, Addon, AddonMeta, AddonSource},
    manifest::Directory,
    satisfies::exact_version,
};
use mcman_types::Side;

use crate::{
    entry_name,
    kdl::{
        describe,
        draft::ManifestDraft,
        field_edit::{remove_entry, set_property},
        nodes, spacing, use_node, KdlPack,
    },
    Edit, EditError, Entry, EntryId, InsertionPoint, NewAddon, ReleaseFile,
};

pub fn apply(pack: &mut KdlPack, edit: &Edit) -> Result<Option<EntryId>, EditError> {
    let mut draft = ManifestDraft::parse(&pack.text)?;
    let mut updated = pack.updated.clone();
    let id = match edit {
        Edit::Add { place, addon } => {
            if let Some(version) = &addon.version {
                updated.insert(entry_name(&addon.source), version.clone());
            }
            Some(add(&mut draft, pack, place, addon)?)
        }
        Edit::AddNode {
            place,
            node,
            fields,
        } => Some(add_node(&mut draft, place, node, fields)?),
        Edit::Remove { id } => {
            draft.take_line(id)?;
            None
        }
        Edit::Move { id, place } => {
            let place = after_removal(place, id)?;
            let line = draft.take_line(id)?;
            Some(draft.put_line(&place, line)?)
        }
        Edit::SetSide { id, side } => {
            let side = side.map(|side| KdlValue::String(side.name().to_owned()));
            set_property(draft.line_mut(id)?, AddonMeta::SIDE_PROPERTY, side);
            Some(id.clone())
        }
        Edit::SetField { id, name, value } => {
            draft.set_field(id, name, value.clone())?;
            Some(id.clone())
        }
        Edit::ClearVersion { id } => {
            updated.remove(&write_version(&mut draft, id, None)?);
            Some(id.clone())
        }
        Edit::Pin { id, release } => {
            let version = Some(release.version_id.as_str());
            updated.remove(&write_version(&mut draft, id, version)?);
            Some(id.clone())
        }
        Edit::SetVersion { id, release } => {
            if let Some(name) = rewrite_pin(&mut draft, id, release)? {
                updated.insert(name, release.version_number.clone());
            }
            Some(id.clone())
        }
    };

    let text = draft.written_like(&pack.text);
    if matches!(edit, Edit::AddNode { .. }) {
        pack.set_text(text, updated);
    } else {
        pack.set_checked_text(text, updated)?;
    }

    Ok(id)
}

impl KdlPack {
    pub fn replace_source(&mut self, id: &EntryId, source: &AddonSource) -> Result<(), EditError> {
        let mut draft = ManifestDraft::parse(&self.text)?;
        let line = draft.line_mut(id)?;
        written_source(line)?;
        while let Some(at) = line.entries().iter().position(|entry| !is_setting(entry)) {
            remove_entry(line, at);
        }
        let written = source.to_kdl(Addon::NODE_NAME);
        for (at, entry) in written.entries().iter().enumerate() {
            line.entries_mut().insert(at, entry.clone());
        }

        self.set_checked_text(draft.written_like(&self.text), self.updated.clone())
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
    let mut line = spacing::on_its_own_line(KdlNode::new(name));
    let takes_children = describe::of_the_file()
        .child(name)
        .is_some_and(|description| !description.children.is_empty());
    if takes_children {
        spacing::ensure_block(&mut line);
    }
    let id = draft.put_line(place, line)?;
    for (field, value) in fields {
        draft.set_field(&id, field, Some(value.clone()))?;
    }

    Ok(id)
}

fn add(
    draft: &mut ManifestDraft,
    pack: &KdlPack,
    place: &InsertionPoint,
    addon: &NewAddon,
) -> Result<EntryId, EditError> {
    let (mut place, new_folder) = match place {
        InsertionPoint::End if !addon.folder.is_empty() => {
            match directory_for(&pack.analysis.entries, addon) {
                Some(directory) => (InsertionPoint::Into(directory), None),
                None => (InsertionPoint::End, Some(addon.folder)),
            }
        }
        place => (place.clone(), None),
    };
    let side = addon
        .side
        .filter(|side| *side != pack.inherited_side(&place));
    if let Some(folder) = new_folder {
        let mut directory = spacing::on_its_own_line(KdlNode::new(Directory::NODE_NAME));
        directory.push(folder);
        spacing::ensure_block(&mut directory);
        place = InsertionPoint::Into(draft.put_line(&place, directory)?);
    }
    let line = spacing::on_its_own_line(use_node(&addon.source, side));

    draft.put_line(&place, line)
}

fn directory_for(entries: &[Entry], addon: &NewAddon) -> Option<EntryId> {
    let directories = Entry::directories_installing_to(entries, addon.folder);
    let side_of = |directory: &Entry| Entry::effective_side(entries, &directory.id);
    let reaches_both = |directory: &&&Entry| matches!(side_of(directory), None | Some(Side::Both));
    let matches_side = |directory: &&&Entry| side_of(directory) == addon.side;

    directories
        .iter()
        .find(reaches_both)
        .or_else(|| directories.iter().find(matches_side))
        .map(|directory| directory.id.clone())
}

fn after_removal(place: &InsertionPoint, removed: &EntryId) -> Result<InsertionPoint, EditError> {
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
        InsertionPoint::Into(id) => InsertionPoint::Into(shifted(id)?),
        InsertionPoint::Before(id) => InsertionPoint::Before(shifted(id)?),
        InsertionPoint::After(id) => InsertionPoint::After(shifted(id)?),
        InsertionPoint::End => InsertionPoint::End,
    })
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
    let source = written_source(draft.line_mut(id)?)?;
    let property = source.version_entry().ok_or(EditError::Unsupported)?.name;
    let version = version.map(|version| KdlValue::String(version.to_owned()));
    draft.set_field(id, property, version)?;

    Ok(entry_name(&source))
}

fn rewrite_pin(
    draft: &mut ManifestDraft,
    id: &EntryId,
    release: &ReleaseFile,
) -> Result<Option<String>, EditError> {
    let line = draft.line_mut(id)?;
    let source = written_source(line)?;
    let property = source.version_entry().ok_or(EditError::Unsupported)?.name;
    let Some(pin) = exact_version(source.version()) else {
        return Ok(Some(entry_name(&source)));
    };
    let version = if looks_like_version_id(pin) {
        &release.version_id
    } else {
        &release.version_number
    };
    set_property(line, property, Some(KdlValue::String(version.clone())));

    Ok(None)
}
