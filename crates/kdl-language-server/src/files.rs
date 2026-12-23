use std::{fs, path::Path};

use mcman_kdl::PathKind;

use crate::{Suggestion, SuggestionKind};

pub fn suggestions(document: &Path, typed: &str, wanted: PathKind) -> Vec<Suggestion> {
    let Some(beside) = document.parent() else {
        return Vec::new();
    };
    let folder = typed.rfind('/').map_or("", |slash| &typed[..=slash]);
    let Ok(entries) = fs::read_dir(beside.join(folder)) else {
        return Vec::new();
    };

    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_folder = entry.path().is_dir();
            let is_offered = !name.starts_with('.') && (is_folder || wanted != PathKind::Folder);

            is_offered.then(|| suggestion(folder, &name, is_folder))
        })
        .collect()
}

fn suggestion(folder: &str, name: &str, is_folder: bool) -> Suggestion {
    let (kind, suffix) = match is_folder {
        true => (SuggestionKind::Folder, "/"),
        false => (SuggestionKind::File, ""),
    };

    Suggestion {
        label: format!("{name}{suffix}"),
        value: format!("{folder}{name}{suffix}"),
        matches: Some(format!("{folder}{name}")),
        kind,
        ..Suggestion::default()
    }
}
