use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use kdl::{KdlDocument, KdlNode, KdlValue};
use mcman_kdl::{EntryDescription, ValueKind};
use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::platform::Platform;

mod entry;
mod locked;
mod package;
mod target;

pub use entry::{Entry, File};
pub use locked::{Locked, LockedAddon, LockedInclude};
pub use package::{DeclaredPackage, LockedPackage};
pub use target::{LockedTarget, PackageEntry};

pub const LOCKFILE_VERSION: u64 = 2;

const LOCKFILE_NAME: &str = "mcman.lock";
const DIRECTORY: EntryDescription = EntryDescription::new(
    "lock:dir",
    ValueKind::Text,
    "the folder the entry is installed into",
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lockfile {
    pub version: u64,
    pub entries: BTreeMap<String, Entry>,
}

#[derive(Debug, Error, Diagnostic)]
pub enum LockfileError {
    #[error("`{path}` cannot be read")]
    #[diagnostic(
        code(mcman::unreadable_lockfile),
        help("Fix it, or delete it to have everything looked up again.")
    )]
    Unreadable {
        path: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("`{path}` is version {version}, but this mcman reads version {LOCKFILE_VERSION}")]
    #[diagnostic(code(mcman::other_lockfile_version))]
    OtherVersion { path: String, version: u64 },
}

#[derive(Deserialize)]
struct Header {
    version: u64,
}

impl Default for Lockfile {
    fn default() -> Self {
        Self {
            version: LOCKFILE_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

impl Lockfile {
    pub fn parse(path: &str, text: &str) -> Result<Option<Self>, LockfileError> {
        if is_version_1(text) {
            return Ok(None);
        }
        let unreadable = |source| LockfileError::Unreadable {
            path: path.to_owned(),
            source,
        };
        let header: Header = serde_json::from_str(text).map_err(unreadable)?;
        if header.version != LOCKFILE_VERSION {
            return Err(LockfileError::OtherVersion {
                path: path.to_owned(),
                version: header.version,
            });
        }

        serde_json::from_str(text).map(Some).map_err(unreadable)
    }

    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a lockfile has only text keys");
        text.push('\n');

        text
    }
}

fn is_version_1(text: &str) -> bool {
    let Ok(document) = text.parse::<KdlDocument>() else {
        return false;
    };

    document.nodes().first().is_some_and(|header| {
        header.name().value() == "lock"
            && header.get("version").and_then(KdlValue::as_integer) == Some(1)
    })
}

pub fn line_of(node: &KdlNode) -> String {
    let mut line = node.name().value().to_owned();

    for entry in node.entries() {
        line.push(' ');
        line.push_str(entry.to_string().trim());
    }
    if let Some(children) = node.children() {
        let children: Vec<String> = children.nodes().iter().map(line_of).collect();
        line.push_str(&format!(" {{ {} }}", children.join("; ")));
    }

    line
}

pub fn key_of(line: &KdlNode, asked_about: &[Platform]) -> String {
    let mut asked_about: Vec<&Platform> = asked_about.iter().collect();
    asked_about.sort_by_key(|platform| platform.kind);
    let platforms: Vec<String> = asked_about
        .iter()
        .map(|platform| match platform.pinned_version() {
            Some(version) => format!("{} {version}", platform.type_name()),
            None => platform.type_name().to_owned(),
        })
        .collect();

    if platforms.is_empty() {
        line_of(line)
    } else {
        format!("{} @ {}", line_of(line), platforms.join(", "))
    }
}

pub fn lockfile_path(manifest: &Path) -> PathBuf {
    manifest.with_file_name(LOCKFILE_NAME)
}
