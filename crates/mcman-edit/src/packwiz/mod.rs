use std::{collections::BTreeMap, path::PathBuf};

use mcman_kdl::KdlNamedNode;
use mcman_model::addons::Addon;
use mcman_modpack::packwiz::{INDEX_TOML, PACK_TOML};
use mcman_types::Side;

use crate::{
    files::PackFiles, Edit, EditError, Entry, EntryId, EntryKind, FileChange, FileContents,
    PackDocument, PackHeader, Place,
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
    fn pack_entry(&self) -> Entry {
        let header = self.header();
        let details = header.version_details();
        let mut entry = Entry::new(EntryId::of_the_pack(), EntryKind::Pack, header.name);
        entry.takes = vec![Addon::NODE_NAME];
        entry.details = details;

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
        self.files.changes(&[INDEX_TOML, PACK_TOML])
    }

    fn replay(&mut self, changes: &[FileChange]) -> Result<(), EditError> {
        let mut files = self.files.replayed(changes, &[PACK_TOML, INDEX_TOML])?;
        if !changes.is_empty() {
            index::refresh(&mut files)?;
        }
        self.files.current = files;

        Ok(())
    }

    fn projects_present(&self, _place: &Place, side: Side) -> Vec<String> {
        Entry::modrinth_projects(&self.entries(), side)
    }

    fn duplicate(&self) -> Box<dyn PackDocument> {
        Box::new(self.clone())
    }
}
