use std::{collections::BTreeMap, path::PathBuf};

use mcman_kdl::KdlNamedNode;
use mcman_model::addons::Addon;
use mcman_modpack::packwiz::{INDEX_TOML, PACK_TOML};
use mcman_types::Side;

use crate::{
    replay::replayed, Edit, EditError, Entry, EntryId, EntryKind, FileChange, PackDocument,
    PackHeader, Place,
};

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
    fn pack_entry(&self) -> Entry {
        let mut entry = Entry::new(EntryId::of_the_pack(), EntryKind::Pack, self.header().name);
        entry.takes = vec![Addon::NODE_NAME];

        entry
    }

    fn header(&self) -> PackHeader {
        tree::header(self)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(self)
    }

    fn holds_only_downloads(&self) -> bool {
        true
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

        let mut paths: Vec<&String> = paths.into_iter().collect();
        paths.sort_by_key(|path| (*path == PACK_TOML, *path == INDEX_TOML));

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

    fn replay(&mut self, changes: &[FileChange]) -> Result<(), EditError> {
        let mut files = self.files.clone();

        for change in changes {
            let path = change
                .path
                .strip_prefix(&self.root)
                .map_err(index::invalid)?;
            let path = path.to_string_lossy().into_owned();
            if path == PACK_TOML || path == INDEX_TOML {
                continue;
            }
            let merged = replayed(change, self.text(&path), files.contains_key(&path))?;
            match merged {
                Some(text) => files.insert(path, PackwizContents::Text(text)),
                None => files.remove(&path),
            };
        }
        if !changes.is_empty() {
            index::refresh(&mut files)?;
        }
        self.files = files;

        Ok(())
    }

    fn projects_present(&self, _place: &Place, side: Side) -> Vec<String> {
        tree::projects_present(self, side)
    }

    fn duplicate(&self) -> Box<dyn PackDocument> {
        Box::new(self.clone())
    }
}
