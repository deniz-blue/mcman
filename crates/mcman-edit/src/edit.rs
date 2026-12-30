use mcman_model::{addons::AddonSource, package::source::download::Download};
use mcman_types::Side;
use thiserror::Error;

use crate::EntryId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertionPoint {
    Into(EntryId),
    Before(EntryId),
    After(EntryId),
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseFile {
    pub version_id: String,
    pub version_number: String,
    pub file_name: String,
    pub url: String,
    pub sha512: String,
    pub sha1: String,
    pub size: Option<u64>,
}

impl ReleaseFile {
    pub fn is_written_as(&self, written: &str) -> bool {
        self.version_id == written || self.version_number == written
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAddon {
    pub title: String,
    pub source: AddonSource,
    pub side: Option<Side>,
    pub folder: &'static str,
    pub version: Option<String>,
    pub download: Option<Download>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    Number(i128),
    YesOrNo(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Add {
        place: InsertionPoint,
        addon: Box<NewAddon>,
    },
    AddNode {
        place: InsertionPoint,
        node: String,
        fields: Vec<(String, FieldValue)>,
    },
    Remove {
        id: EntryId,
    },
    Move {
        id: EntryId,
        place: InsertionPoint,
    },
    SetSide {
        id: EntryId,
        side: Option<Side>,
    },
    SetVersion {
        id: EntryId,
        release: ReleaseFile,
    },
    ClearVersion {
        id: EntryId,
    },
    Pin {
        id: EntryId,
        release: ReleaseFile,
    },
    SetField {
        id: EntryId,
        name: String,
        value: Option<FieldValue>,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    #[error("that entry is gone")]
    NoSuchEntry,
    #[error("this format cannot do that here")]
    Unsupported,
    #[error("it shares a line with something else, edit the file by hand")]
    SharedLine,
    #[error("cannot move something into itself")]
    IntoItself,
    #[error("`{0}` already exists")]
    AlreadyExists(String),
    #[error("`{0}` was changed on disk in the same place, quit and open it again")]
    ChangedOnDisk(String),
    #[error("{0}")]
    Invalid(String),
}
