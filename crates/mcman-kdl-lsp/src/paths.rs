use std::{ops::Range, path::PathBuf};

use mcman_kdl::{NodeDescription, PathKind, ValueKind};
use url::Url;

use crate::{nodes::nodes, Document, DocumentFinding, DocumentSeverity, TextLink};

struct PathValue {
    range: Range<usize>,
    wanted: PathKind,
    path: PathBuf,
}

pub fn missing(root: &NodeDescription, document: &Document) -> Vec<DocumentFinding> {
    path_values(root, document)
        .into_iter()
        .filter_map(|value| {
            let message = match value.wanted {
                PathKind::File if !value.path.is_file() => "there is no file",
                PathKind::Folder if !value.path.is_dir() => "there is no folder",
                PathKind::Any if !value.path.exists() => "there is nothing",
                _ => return None,
            };

            Some(DocumentFinding {
                message: format!("{message} at {}", value.path.display()),
                severity: DocumentSeverity::Error,
                range: value.range,
            })
        })
        .collect()
}

pub fn links(root: &NodeDescription, document: &Document) -> Vec<TextLink> {
    path_values(root, document)
        .into_iter()
        .filter(|value| value.path.exists())
        .filter_map(|value| {
            Some(TextLink {
                target: Url::from_file_path(&value.path).ok()?,
                range: value.range,
            })
        })
        .collect()
}

fn path_values(root: &NodeDescription, document: &Document) -> Vec<PathValue> {
    let Some(beside) = document.path.as_deref().and_then(|path| path.parent()) else {
        return Vec::new();
    };
    nodes(root, &document.text)
        .into_iter()
        .flat_map(|node| node.written)
        .filter_map(|written| {
            let wanted = match written.entry.values {
                ValueKind::Path(wanted) => wanted,
                ValueKind::Location if !written.text.contains("://") => PathKind::File,
                _ => return None,
            };

            Some(PathValue {
                path: beside.join(&written.text),
                range: written.range,
                wanted,
            })
        })
        .collect()
}
