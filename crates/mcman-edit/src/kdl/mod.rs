use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use kdl::KdlDocument;
use mcman_kdl::{KdlNamedNode, KdlWrite};
use mcman_model::{
    addons::{Addon, AddonMeta, AddonSource},
    manifest::Manifest,
};
use mcman_types::Side;

use crate::{
    replay::replayed, DocumentKind, Edit, EditError, Entry, EntryId, FileContents, FileRewrite,
    InsertionPoint, LineProblem, PackDocument, PackHeader,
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

#[derive(Clone)]
pub struct KdlPack {
    path: PathBuf,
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
}

fn innermost(entries: &[Entry], document: &KdlDocument, at: usize) -> Option<EntryId> {
    let holding = entries.iter().find(|entry| {
        nodes::node(document, &entry.id).is_ok_and(|node| nodes::contains(node, at))
    })?;

    Some(innermost(&holding.children, document, at).unwrap_or_else(|| holding.id.clone()))
}

impl PackDocument for KdlPack {
    fn kind(&self) -> DocumentKind {
        DocumentKind::Manifest
    }

    fn header(&self) -> PackHeader {
        header::header(&self.text, &self.name)
    }

    fn manifest(&self) -> Option<&Path> {
        Some(&self.path)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(&self.text, &self.updated)
    }

    fn pack_entry(&self) -> Entry {
        tree::pack_entry(&self.text, &self.header().name)
    }

    fn entries_in_target(&self, target: &EntryId) -> Vec<EntryId> {
        reach::entries_in_target(&self.text, target)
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

    fn projects_present(&self, place: &InsertionPoint, side: Side) -> Vec<String> {
        presence::projects_present(&self.text, place, side)
    }

    fn problems(&self) -> Vec<LineProblem> {
        problems::in_text(&self.text)
    }

    fn entries_to_resolve_again(&self) -> Vec<String> {
        let entries = self.entries();

        self.updated
            .keys()
            .filter(|name| tree::has_project(&entries, name))
            .cloned()
            .collect()
    }
}
