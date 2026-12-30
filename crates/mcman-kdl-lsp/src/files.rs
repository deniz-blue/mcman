use std::path::Path;

use mcman_io::fs::paths_in;
use mcman_kdl::PathKind;

use crate::{Suggestion, SuggestionKind};

pub fn suggestions(document: &Path, typed: &str, wanted: PathKind) -> Vec<Suggestion> {
    let Some(beside) = document.parent() else {
        return Vec::new();
    };
    let folder = typed.rfind('/').map_or("", |slash| &typed[..=slash]);
    paths_in(&beside.join(folder))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_owned();
            let is_folder = path.is_dir();
            let is_offered = !name.starts_with('.') && (is_folder || wanted != PathKind::Folder);

            is_offered.then(|| suggestion(folder, &name, is_folder))
        })
        .collect()
}

fn suggestion(folder: &str, name: &str, is_folder: bool) -> Suggestion {
    let (kind, suffix) = if is_folder {
        (SuggestionKind::Folder, "/")
    } else {
        (SuggestionKind::File, "")
    };

    Suggestion {
        label: format!("{name}{suffix}"),
        value: format!("{folder}{name}{suffix}"),
        matches: Some(format!("{folder}{name}")),
        kind,
        ..Suggestion::default()
    }
}
