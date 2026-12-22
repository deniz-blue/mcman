use std::{collections::BTreeMap, path::PathBuf};

use mcman_types::Side;

use crate::{Edit, EditError, Entry, EntryId, FileChange, PackDocument, PackHeader, Place};

mod apply;
mod ignore;
mod index;
mod metafile;
mod tree;

pub use self::ignore::PackwizIgnore;

pub const METAFILE_SUFFIX: &str = ".pw.toml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackwizContents {
    Text(String),
    Sha256(String),
}

#[derive(Clone)]
pub struct PackwizFolderPack {
    root: PathBuf,
    ignore: PackwizIgnore,
    original: BTreeMap<String, PackwizContents>,
    files: BTreeMap<String, PackwizContents>,
}

impl PackwizFolderPack {
    pub fn new(
        root: PathBuf,
        ignore: PackwizIgnore,
        files: BTreeMap<String, PackwizContents>,
    ) -> Result<Self, EditError> {
        index::check(&files)?;

        Ok(Self {
            root,
            ignore,
            original: files.clone(),
            files,
        })
    }

    fn text(&self, path: &str) -> Option<&str> {
        match self.files.get(path) {
            Some(PackwizContents::Text(text)) => Some(text),
            _ => None,
        }
    }
}

impl PackDocument for PackwizFolderPack {
    fn header(&self) -> PackHeader {
        tree::header(self)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(self)
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[Some(Side::Client), Some(Side::Server), Some(Side::Both)]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        apply::apply(self, edit)
    }

    fn changes(&self) -> Vec<FileChange> {
        let paths: std::collections::BTreeSet<&String> =
            self.original.keys().chain(self.files.keys()).collect();
        let text = |contents: Option<&PackwizContents>| match contents {
            Some(PackwizContents::Text(text)) => Some(text.clone()),
            _ => None,
        };

        paths
            .into_iter()
            .filter(|path| self.original.get(*path) != self.files.get(*path))
            .map(|path| FileChange {
                path: self.root.join(path),
                before: text(self.original.get(path)),
                after: text(self.files.get(path)),
            })
            .collect()
    }

    fn present_wherever(&self, _place: &Place, side: Side) -> Vec<String> {
        tree::present_wherever(self, side)
    }

    fn duplicate(&self) -> Box<dyn PackDocument> {
        Box::new(self.clone())
    }
}
