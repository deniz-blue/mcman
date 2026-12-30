use std::collections::{BTreeMap, BTreeSet};

use mcman_io::relative_path::RelativePath;
use miette::{bail, Result};

use crate::pull::{
    change::{Change, PullAction},
    FolderChanges,
};

impl FolderChanges {
    pub fn named(&self, names: &[String]) -> Result<Vec<Change>> {
        let mut picked: BTreeMap<usize, BTreeSet<RelativePath>> = BTreeMap::new();

        for name in names {
            let wanted = RelativePath::parse(name.trim_end_matches('/'))?;
            let mut matched = false;

            for (index, change) in self.changes.iter().enumerate() {
                let is_listed_so =
                    RelativePath::parse(change.path.trim_end_matches('/'))? == wanted;
                let files: Vec<&RelativePath> = change
                    .files
                    .iter()
                    .filter(|file| {
                        is_listed_so
                            || !wanted.is_root() && file.as_path().starts_with(wanted.as_path())
                    })
                    .collect();
                if files.is_empty() {
                    continue;
                }
                matched = true;
                picked
                    .entry(index)
                    .or_default()
                    .extend(files.into_iter().cloned());
            }

            if !matched {
                bail!("`{name}` is not one of the changes in `{}`", self.target());
            }
        }

        Ok(picked
            .into_iter()
            .map(|(index, files)| narrowed(&self.changes[index], &files))
            .collect())
    }
}

fn narrowed(change: &Change, files: &BTreeSet<RelativePath>) -> Change {
    let PullAction::CopyToProject { copies, .. } = &change.action else {
        return change.clone();
    };
    if files.len() == change.files.len() {
        return change.clone();
    }

    let copies: Vec<_> = copies
        .iter()
        .filter(|copy| files.contains(&copy.file.path))
        .cloned()
        .collect();
    let path = match copies.as_slice() {
        [only] => only.file.path.to_string(),
        _ => change.path.clone(),
    };

    Change {
        path,
        files: copies.iter().map(|copy| copy.file.path.clone()).collect(),
        is_conflict: copies
            .iter()
            .any(|copy| !copy.is_declared && copy.overwrites()),
        action: PullAction::CopyToProject {
            copies,
            folder: None,
        },
        ..change.clone()
    }
}
