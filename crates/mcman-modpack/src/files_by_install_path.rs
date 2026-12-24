use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_types::Side;
use miette::Diagnostic;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedFile {
    pub hash: String,
    pub side: Side,
    pub keeps_player_edits: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insertion {
    Added,
    AlreadyThere,
}

#[derive(Debug, Default)]
pub struct FilesByInstallPath(BTreeMap<RelativePath, Vec<PackedFile>>);

impl FilesByInstallPath {
    pub fn insert(
        &mut self,
        path: &RelativePath,
        file: PackedFile,
    ) -> Result<Insertion, ConflictingFiles> {
        self.insert_unless(path, file, |_, _| true)
    }

    pub fn insert_for_another_side(
        &mut self,
        path: &RelativePath,
        file: PackedFile,
    ) -> Result<Insertion, ConflictingFiles> {
        self.insert_unless(path, file, |held, added| {
            held.side.overlaps(added.side) || held.hash != added.hash
        })
    }

    fn insert_unless(
        &mut self,
        path: &RelativePath,
        file: PackedFile,
        collide: impl Fn(&PackedFile, &PackedFile) -> bool,
    ) -> Result<Insertion, ConflictingFiles> {
        let held = self.0.entry(path.clone()).or_default();

        if held.contains(&file) {
            return Ok(Insertion::AlreadyThere);
        }
        if let Some(other) = held.iter().find(|other| collide(other, &file)) {
            return Err(ConflictingFiles::between(path, other, &file));
        }
        held.push(file);

        Ok(Insertion::Added)
    }
}

#[derive(Debug, Error, Diagnostic)]
pub enum ConflictingFiles {
    #[error("`{path}` is listed for side `{first}` and again for side `{second}`")]
    #[diagnostic(
        code(mcman::listed_for_two_sides),
        help("A pack lists each path once, so it can't hold one file for the client and another for the server.")
    )]
    Sides {
        path: RelativePath,
        first: Side,
        second: Side,
    },

    #[error("two different files are installed at `{path}`")]
    #[diagnostic(
        code(mcman::two_files_at_one_path),
        help("A pack lists each file once. Remove one of them, or put it in another directory.")
    )]
    Contents { path: RelativePath },
}

impl ConflictingFiles {
    fn between(path: &RelativePath, first: &PackedFile, second: &PackedFile) -> Self {
        let path = path.clone();

        if first.side == second.side {
            Self::Contents { path }
        } else {
            Self::Sides {
                path,
                first: first.side,
                second: second.side,
            }
        }
    }
}
