use std::{collections::BTreeMap, path::PathBuf};

use mcman_modpack::packwiz::{INDEX_TOML, PACK_TOML};
use mcman_types::Side;

use crate::{
    files::PackFiles, Actions, Edit, EditError, Entry, EntryId, FileContents, FileRewrite,
    PackDocument, PackHeader,
};

mod apply;
mod ignore;
mod index;
pub(crate) mod metafile;
mod tree;

pub use self::ignore::PackwizIgnore;

pub const METAFILE_SUFFIX: &str = ".pw.toml";

#[derive(Clone)]
pub struct PackwizFolderPack {
    ignore: PackwizIgnore,
    files: PackFiles,
}

impl PackwizFolderPack {
    pub fn new(
        root: PathBuf,
        ignore: PackwizIgnore,
        files: BTreeMap<String, FileContents>,
    ) -> Result<Self, EditError> {
        index::check(&files)?;

        Ok(Self {
            ignore,
            files: PackFiles::new(root, files),
        })
    }

    fn text(&self, path: &str) -> Option<&str> {
        self.files.text(path)
    }
}

impl PackDocument for PackwizFolderPack {
    fn header(&self) -> PackHeader {
        tree::header(self)
    }

    fn entries(&self) -> Vec<Entry> {
        tree::entries(self)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        if *id == EntryId::of_the_pack() {
            self.header().version_details()
        } else {
            tree::details(self, id)
        }
    }

    fn actions(&self, entry: &Entry) -> Actions {
        if entry.addon_item().is_none() {
            return Actions::default();
        }
        let is_modrinth = entry.modrinth().is_some();

        Actions {
            remove: true,
            relocate: true,
            set_side: true,
            update: is_modrinth && !entry.is_pinned(),
            version_field: is_modrinth.then_some("version"),
            ..Actions::default()
        }
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[Some(Side::Client), Some(Side::Server), Some(Side::Both)]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        apply::apply(self, edit)
    }

    fn changes(&self) -> Vec<FileRewrite> {
        self.files.changes(&[INDEX_TOML, PACK_TOML])
    }

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError> {
        let mut files = self.files.replayed(changes, &[PACK_TOML, INDEX_TOML])?;
        if !changes.is_empty() {
            let rewritten = match self.files.change_to(INDEX_TOML, changes) {
                Some(change) => index::rewritten_tables(change)?,
                None => Default::default(),
            };
            index::refresh(&mut files, &rewritten)?;
        }
        self.files.current = files;

        Ok(())
    }
}
