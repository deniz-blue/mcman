use std::collections::HashMap;

use mcman_io::relative_path::RelativePath;
use mcman_types::Side;

use crate::target_file::TargetFile;

pub(super) fn merge_same_files(files: Vec<TargetFile>) -> Vec<TargetFile> {
    let mut merged: Vec<TargetFile> = Vec::with_capacity(files.len());
    let mut at_path: HashMap<RelativePath, Vec<usize>> = HashMap::new();

    for file in files {
        let indices = at_path.entry(file.path.clone()).or_default();

        match indices
            .iter()
            .find(|&&index| mergeable(&merged[index], &file))
        {
            Some(&index) => absorb(&mut merged[index], &file),
            None => {
                indices.push(merged.len());
                merged.push(file);
            }
        }
    }

    merged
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
