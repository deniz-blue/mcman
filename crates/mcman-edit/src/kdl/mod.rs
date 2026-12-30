use std::{collections::BTreeMap, path::PathBuf};

use kdl::KdlDocument;
use mcman_kdl::{DecodeError, KdlNamedNode, KdlWrite};
use mcman_model::{
    addons::{Addon, AddonKind, AddonMeta, AddonSource},
    manifest::{Line, Manifest},
};
use mcman_types::Side;

use crate::{
    replay::replayed, Actions, Edit, EditError, Entry, EntryField, EntryId, FileContents,
    FileRewrite, InsertionPoint, Item, ListedIn, PackDocument, PackHeader,
};

mod apply;
mod blocks;
mod describe;
mod field_edit;
mod fields;
mod header;
mod insert;
mod line;
mod nodes;
mod presence;
mod problems;
mod properties;
mod reach;
mod tree;

pub use describe::blank_fields;

pub fn use_line(source: &AddonSource, side: Option<Side>) -> String {
    let mut node = source.to_kdl(Addon::NODE_NAME);
    let meta = AddonMeta {
        side,
        ..AddonMeta::default()
    };
    meta.write(&mut node);

    node.to_string().trim().to_owned()
}

pub fn actions(entry: &Entry) -> Actions {
    if matches!(entry.item, Item::Pack { .. } | Item::OnDisk) {
        return Actions::NONE;
    }
    let is_free = !entry
        .addon_item()
        .is_some_and(|addon| addon.listed_in == ListedIn::Package);
    let is_pinned_by_hand = matches!(
        entry.addon_kind(),
        Some(AddonKind::CurseForge | AddonKind::Hangar | AddonKind::Spigot | AddonKind::GitHub)
    );
    let version_entry = entry.addon().and_then(AddonSource::version_entry);

    Actions {
        remove: true,
        relocate: true,
        set_side: takes_a_side(entry),
        update: is_free && entry.modrinth().is_some(),
        pin: is_free && is_pinned_by_hand,
        version_field: version_entry.map(|version| version.name),
    }
}

fn takes_a_side(entry: &Entry) -> bool {
    let names_a_source = entry
        .addon_item()
        .is_some_and(|addon| addon.listed_in != ListedIn::Pack);

    !names_a_source
        && describe::of_row(entry).is_some_and(|description| {
            description
                .entries
                .iter()
                .any(|taken| taken.entry.name == AddonMeta::SIDE_PROPERTY)
        })
}

#[derive(Clone)]
pub struct KdlPack {
    pub path: PathBuf,
    name: String,
    original: String,
    text: String,
    updated: BTreeMap<String, String>,
}

impl KdlPack {
    pub fn parse(path: PathBuf, name: String, text: String) -> Result<Self, EditError> {
        Ok(Self {
            path,
            name,
            original: text.clone(),
            text,
            updated: BTreeMap::new(),
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn replace_source(&mut self, id: &EntryId, source: &AddonSource) -> Result<(), EditError> {
        apply::replace_source(self, id, source)
    }

    pub fn inherited_side(&self, place: &InsertionPoint) -> Side {
        presence::inherited_side(&self.text, place)
    }

    pub fn entry_at(&self, byte_offset: usize) -> Option<EntryId> {
        let document = Manifest::read_text(&self.text).document;

        innermost(&self.entries(), &document, byte_offset)
    }

    pub fn pack_entry(&self) -> Entry {
        tree::pack_entry(&self.text, &self.header().name)
    }

    pub fn takes(&self, entry: &Entry) -> Vec<&'static str> {
        let has_its_source = matches!(entry.item, Item::Line(Line::Include(_)));
        let taken = describe::of_row(entry)
            .into_iter()
            .flat_map(|description| &description.children);

        taken
            .map(|child| child.name)
            .filter(|child| !(has_its_source && *child == Addon::NODE_NAME))
            .collect()
    }

    pub fn entries_in_target(&self, target: &EntryId) -> Vec<EntryId> {
        reach::entries_in_target(&self.text, target)
    }

    pub fn projects_present(&self, place: &InsertionPoint, side: Side) -> Vec<String> {
        presence::projects_present(&self.text, place, side)
    }

    pub fn problems(&self) -> Vec<DecodeError> {
        problems::of(&Manifest::read_text(&self.text))
    }

    pub fn line_of(&self, problem: &DecodeError) -> usize {
        let before = &self.text[..self.text.floor_char_boundary(problem.at.offset())];

        before.matches('\n').count() + 1
    }

    pub fn entries_to_resolve_again(&self) -> Vec<String> {
        let entries = self.entries();

        self.updated
            .keys()
            .filter(|name| tree::has_project(&entries, name))
            .cloned()
            .collect()
    }
}

fn innermost(entries: &[Entry], document: &KdlDocument, at: usize) -> Option<EntryId> {
    let holding = entries.iter().find(|entry| {
        nodes::node(document, &entry.id).is_ok_and(|node| nodes::contains(node, at))
    })?;

    Some(innermost(&holding.children, document, at).unwrap_or_else(|| holding.id.clone()))
}

impl PackDocument for KdlPack {
    fn header(&self) -> PackHeader {
        header::header(&self.text, &self.name)
    }

    fn manifest(&self) -> Option<&KdlPack> {
        Some(self)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(&self.text, &self.updated)
    }

    fn actions(&self, entry: &Entry) -> Actions {
        actions(entry)
    }

    fn fields(&self, id: &EntryId) -> Vec<EntryField> {
        tree::fields(&self.text, id)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        tree::details(&self.text, id)
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[
            None,
            Some(Side::Client),
            Some(Side::Server),
            Some(Side::Both),
        ]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        apply::apply(self, edit)
    }

    fn changes(&self) -> Vec<FileRewrite> {
        if self.text == self.original {
            return Vec::new();
        }

        vec![FileRewrite {
            path: self.path.clone(),
            before: Some(self.original.clone().into()),
            after: Some(self.text.clone().into()),
        }]
    }

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError> {
        for change in changes.iter().filter(|change| change.path == self.path) {
            let on_disk = FileContents::from(self.text.clone());
            let replayed = replayed(change, Some(&on_disk))?;
            let text = replayed
                .as_ref()
                .and_then(FileContents::text)
                .unwrap_or_default()
                .to_owned();
            apply::check(&self.text, &text).map_err(EditError::Invalid)?;
            self.text = text;
        }

        Ok(())
    }
}
