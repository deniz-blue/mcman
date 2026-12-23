use std::{collections::BTreeMap, path::PathBuf};

use mcman_types::Side;

use crate::{
    replay::replayed, Edit, EditError, Entry, EntryId, FileChange, PackDocument, PackHeader, Place,
};

mod apply;
mod blocks;
mod insert;
mod nodes;
mod presence;
mod properties;
mod tree;

pub use self::tree::entry_name;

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
        apply::check(&text).map_err(EditError::Invalid)?;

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
}

impl PackDocument for KdlPack {
    fn header(&self) -> PackHeader {
        tree::header(&self.text, &self.name)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(&self.text, &self.updated)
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

    fn changes(&self) -> Vec<FileChange> {
        if self.text == self.original {
            return Vec::new();
        }

        vec![FileChange {
            path: self.path.clone(),
            before: Some(self.original.clone()),
            after: Some(self.text.clone()),
        }]
    }

    fn replay(&mut self, changes: &[FileChange]) -> Result<(), EditError> {
        for change in changes.iter().filter(|change| change.path == self.path) {
            let text = replayed(change, Some(&self.text), true)?.unwrap_or_default();
            apply::check(&text).map_err(EditError::Invalid)?;
            self.text = text;
        }

        Ok(())
    }

    fn projects_present(&self, place: &Place, side: Side) -> Vec<String> {
        presence::projects_present(&self.text, place, side)
    }

    fn entries_to_resolve_again(&self) -> Vec<String> {
        let entries = self.entries();

        self.updated
            .keys()
            .filter(|name| tree::has_project(&entries, name))
            .cloned()
            .collect()
    }

    fn duplicate(&self) -> Box<dyn PackDocument> {
        Box::new(self.clone())
    }
}
