use std::collections::HashMap;

use mcman_io::relative_path::RelativePath;
use mcman_model::manifest::EntryKind;
use mcman_types::Side;
use miette::Diagnostic;
use thiserror::Error;

use crate::target_file::TargetFile;

#[derive(Debug, Error, Diagnostic)]
#[error("`{first}` and `{second}` put different files at `{path}`")]
#[diagnostic(code(mcman::two_files_at_one_path))]
pub struct TwoFilesAtOnePath {
    pub path: RelativePath,
    pub first: String,
    pub second: String,
    #[help]
    pub help: &'static str,
}

pub(super) fn one_file_per_path(
    files: Vec<TargetFile>,
    holds_a_file_per_side: bool,
) -> Result<Vec<TargetFile>, TwoFilesAtOnePath> {
    let (included, declared): (Vec<_>, Vec<_>) = files.into_iter().partition(is_included);
    let mut merged = FilesByPath {
        files: Vec::with_capacity(declared.len() + included.len()),
        at_path: HashMap::new(),
        holds_a_file_per_side,
    };

    for file in declared.into_iter().chain(included) {
        merged.add(file)?;
    }

    Ok(merged.files)
}

struct FilesByPath {
    files: Vec<TargetFile>,
    at_path: HashMap<RelativePath, Vec<usize>>,
    holds_a_file_per_side: bool,
}

impl FilesByPath {
    fn add(&mut self, mut file: TargetFile) -> Result<(), TwoFilesAtOnePath> {
        if is_included(&file) {
            let Some(side) = self.side_not_replaced(&file) else {
                return Ok(());
            };
            file.side = side;
        }

        let conflicting = self
            .sharing_path(&file.path)
            .map(|index| &self.files[index])
            .find(|held| !mergeable(held, &file) && self.sides_collide(held.side, file.side));
        if let Some(held) = conflicting {
            return Err(self.conflict(held, &file));
        }

        let same = self
            .sharing_path(&file.path)
            .find(|&index| mergeable(&self.files[index], &file));
        match same {
            Some(index) => absorb(&mut self.files[index], &file),
            None => {
                self.at_path
                    .entry(file.path.clone())
                    .or_default()
                    .push(self.files.len());
                self.files.push(file);
            }
        }

        Ok(())
    }

    fn sharing_path(&self, path: &RelativePath) -> impl Iterator<Item = usize> + '_ {
        self.at_path.get(path).into_iter().flatten().copied()
    }

    fn side_not_replaced(&self, included: &TargetFile) -> Option<Side> {
        self.sharing_path(&included.path)
            .map(|index| &self.files[index])
            .filter(|held| !is_included(held) && !mergeable(held, included))
            .try_fold(included.side, |side, held| {
                self.side_without(side, held.side)
            })
    }

    fn side_without(&self, side: Side, replaced: Side) -> Option<Side> {
        if !self.sides_collide(side, replaced) {
            return Some(side);
        }

        match (side, replaced) {
            (Side::Both, Side::Client) if self.holds_a_file_per_side => Some(Side::Server),
            (Side::Both, Side::Server) if self.holds_a_file_per_side => Some(Side::Client),
            _ => None,
        }
    }

    fn sides_collide(&self, first: Side, second: Side) -> bool {
        !self.holds_a_file_per_side || first.overlaps(second)
    }

    fn conflict(&self, first: &TargetFile, second: &TargetFile) -> TwoFilesAtOnePath {
        let help = if !first.side.overlaps(second.side) {
            "This target gets both sides in one folder. Use `type=server` or `type=client`."
        } else if is_included(first) && is_included(second) {
            "Add a `use` for this path to say which file you want."
        } else {
            "Remove one of them, or put it in another directory."
        };

        TwoFilesAtOnePath {
            path: first.path.clone(),
            first: first.declared_by.clone(),
            second: second.declared_by.clone(),
            help,
        }
    }
}

fn is_included(file: &TargetFile) -> bool {
    file.kind == EntryKind::Include
}

fn mergeable(held: &TargetFile, added: &TargetFile) -> bool {
    let overwrite_agrees = match (held.overwrite, added.overwrite) {
        (Some(held), Some(added)) => held == added,
        _ => true,
    };

    overwrite_agrees && held.contents.is_same_file_as(&added.contents)
}

fn absorb(held: &mut TargetFile, added: &TargetFile) {
    held.overwrite = held.overwrite.or(added.overwrite);
    if held.side != added.side {
        held.side = Side::Both;
    }
}
