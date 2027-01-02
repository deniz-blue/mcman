use std::collections::HashMap;

use mcman_io::relative_path::RelativePath;
use mcman_model::manifest::EntryNodeKind;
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
    writes_metafiles: bool,
) -> Result<Vec<TargetFile>, TwoFilesAtOnePath> {
    let (mut included, mut declared): (Vec<_>, Vec<_>) = files.into_iter().partition(is_included);
    if writes_metafiles {
        for files in [&mut included, &mut declared] {
            files.sort_by_key(|file| file.meta.side() != Side::Both);
        }
    }
    let mut merged = MergedFiles {
        files: Vec::with_capacity(declared.len() + included.len()),
        at_path: HashMap::new(),
        holds_a_file_per_side,
        writes_metafiles,
    };

    for file in declared.into_iter().chain(included) {
        merged.add(file)?;
    }

    Ok(merged.files)
}

struct MergedFiles {
    files: Vec<TargetFile>,
    at_path: HashMap<RelativePath, Vec<usize>>,
    holds_a_file_per_side: bool,
    writes_metafiles: bool,
}

impl MergedFiles {
    fn add(&mut self, mut file: TargetFile) -> Result<(), TwoFilesAtOnePath> {
        if is_included(&file) {
            let Some(side) = self.side_not_replaced(&file) else {
                return Ok(());
            };
            file.meta.side = Some(side);
        }

        let conflicting = self
            .sharing_path(&file.path)
            .map(|index| &self.files[index])
            .find(|held| {
                !self.mergeable(held, &file)
                    && self.sides_collide(held.meta.side(), file.meta.side())
            });
        if let Some(held) = conflicting {
            return Err(TwoFilesAtOnePath::between(held, &file));
        }

        let same = self
            .sharing_path(&file.path)
            .find(|&index| self.mergeable(&self.files[index], &file));
        if let Some(index) = same {
            absorb(&mut self.files[index], &file);
        } else {
            self.at_path
                .entry(file.path.clone())
                .or_default()
                .push(self.files.len());
            self.files.push(file);
        }

        Ok(())
    }

    fn mergeable(&self, held: &TargetFile, added: &TargetFile) -> bool {
        let overwrite_agrees = match (held.meta.overwrite, added.meta.overwrite) {
            (Some(held), Some(added)) => held == added,
            _ => true,
        };

        overwrite_agrees
            && held.contents.is_same_file_as(&added.contents)
            && !self.needs_two_metafiles(held, added)
    }

    fn needs_two_metafiles(&self, first: &TargetFile, second: &TargetFile) -> bool {
        self.writes_metafiles
            && !first.meta.side().overlaps(second.meta.side())
            && (first.meta.metafile.is_some() || second.meta.metafile.is_some())
            && first.metafile_name(None) != second.metafile_name(None)
    }

    fn sharing_path(&self, path: &RelativePath) -> impl Iterator<Item = usize> + '_ {
        self.at_path.get(path).into_iter().flatten().copied()
    }

    fn side_not_replaced(&self, included: &TargetFile) -> Option<Side> {
        self.sharing_path(&included.path)
            .map(|index| &self.files[index])
            .filter(|held| !is_included(held) && !self.mergeable(held, included))
            .try_fold(included.meta.side(), |side, held| {
                self.side_without(side, held.meta.side())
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
}

fn is_included(file: &TargetFile) -> bool {
    file.kind == EntryNodeKind::Include
}

fn absorb(held: &mut TargetFile, added: &TargetFile) {
    let meta = &mut held.meta;
    meta.overwrite = meta.overwrite.or(added.meta.overwrite);
    meta.name = meta.name.take().or_else(|| added.meta.name.clone());
    meta.metafile = meta.metafile.take().or_else(|| added.meta.metafile.clone());
    meta.optional = meta
        .optional
        .take()
        .filter(|_| added.meta.optional.is_some());
    if meta.side() != added.meta.side() {
        meta.side = Some(Side::Both);
    }
}

impl TwoFilesAtOnePath {
    fn between(first: &TargetFile, second: &TargetFile) -> Self {
        let help = if !first.meta.side().overlaps(second.meta.side()) {
            "This target gets both sides in one folder. Use `type=server` or `type=client`."
        } else if is_included(first) && is_included(second) {
            "Add a `use` for this path to say which file you want."
        } else {
            "Remove one of them, or put it in another directory."
        };

        Self {
            path: first.path.clone(),
            first: first.declared_by.clone(),
            second: second.declared_by.clone(),
            help,
        }
    }
}
