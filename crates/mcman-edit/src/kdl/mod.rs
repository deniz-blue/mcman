use std::{collections::BTreeMap, path::PathBuf};

use kdl::{KdlDocument, KdlNode};
use mcman_kdl::{DecodeError, KdlNamedNode, KdlWrite};
use mcman_model::{
    addons::{Addon, AddonKind, AddonMeta, AddonSource},
    manifest::{Line, Manifest, ReadManifest},
};
use mcman_types::Side;

use crate::{
    introduced_problems, replay::replayed, Actions, Edit, EditError, Entry, EntryField, EntryId,
    FileContents, FileRewrite, Item, ListedIn, PackDocument, PackHeader,
};

mod apply;
mod comments;
mod describe;
mod draft;
mod field_edit;
mod fields;
mod header;
mod line;
mod nodes;
mod presence;
mod problems;
mod reach;
mod spacing;
mod tree;

pub use describe::blank_fields;

pub fn use_line(source: &AddonSource, side: Option<Side>) -> String {
    use_node(source, side).to_string().trim().to_owned()
}

fn use_node(source: &AddonSource, side: Option<Side>) -> KdlNode {
    let mut node = source.to_kdl(Addon::NODE_NAME);
    let meta = AddonMeta {
        side,
        ..AddonMeta::default()
    };
    meta.write(&mut node);

    node
}

pub fn actions(entry: &Entry) -> Actions {
    if matches!(entry.item, Item::Pack | Item::OnDisk) {
        return Actions::default();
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
    read: ReadManifest,
    updated: BTreeMap<String, String>,
}

impl KdlPack {
    pub fn parse(path: PathBuf, name: String, text: String) -> Result<Self, EditError> {
        Ok(Self {
            path,
            name,
            original: text.clone(),
            read: Manifest::read_text(&text),
            text,
            updated: BTreeMap::new(),
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn entry_at(&self, byte_offset: usize) -> Option<EntryId> {
        innermost(&self.entries(), &self.read.document, byte_offset)
    }

    pub fn pack_entry(&self) -> Entry {
        tree::pack_entry(&self.read.document, &self.header().name)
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

    pub fn problems(&self) -> Vec<DecodeError> {
        problems::of(&self.read)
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

    fn set_text(&mut self, text: String) {
        self.read = Manifest::read_text(&text);
        self.text = text;
    }

    fn set_checked_text(&mut self, text: String) -> Result<(), EditError> {
        let read = Manifest::read_text(&text);
        let introduced = introduced_problems(problems::of(&self.read), problems::of(&read));
        if !introduced.is_empty() {
            let messages: Vec<String> = introduced
                .into_iter()
                .map(|problem| problem.message)
                .collect();

            return Err(EditError::Invalid(messages.join("; ")));
        }
        self.read = read;
        self.text = text;

        Ok(())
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
        header::header(&self.read.manifest.root, &self.name)
    }

    fn manifest(&self) -> Option<&KdlPack> {
        Some(self)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(&self.read, &self.updated)
    }

    fn actions(&self, entry: &Entry) -> Actions {
        actions(entry)
    }

    fn fields(&self, id: &EntryId) -> Vec<EntryField> {
        tree::fields(&self.read.document, id)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        tree::details(&self.read.document, id)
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
        for change in changes {
            if change.path != self.path {
                continue;
            }
            let on_disk = FileContents::from(self.text.clone());
            let replayed = replayed(change, Some(&on_disk))?;
            let text = replayed
                .as_ref()
                .and_then(FileContents::text)
                .unwrap_or_default()
                .to_owned();
            self.set_checked_text(text)?;
        }

        Ok(())
    }
}
