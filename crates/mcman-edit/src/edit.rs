use kdl::KdlValue;
use mcman_model::{
    addons::{download::DownloadAddon, Addon},
    lockfile::File,
};
use mcman_types::Side;
use thiserror::Error;

use crate::EntryId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsertionPoint {
    Into(EntryId),
    Before(EntryId),
    After(EntryId),
    InFolder(&'static str),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectVersion {
    pub id: String,
    pub number: String,
    pub file: Option<File>,
}

impl ProjectVersion {
    pub fn is_written_as(&self, written: &str) -> bool {
        self.id == written || self.number == written
    }

    pub fn download(&self) -> Result<DownloadAddon, EditError> {
        self.file
            .as_ref()
            .and_then(File::download)
            .filter(|download| !download.url.is_empty())
            .ok_or_else(|| EditError::Invalid(format!("{} has no file to download", self.number)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addition {
    pub addon: Addon,
    pub file: Option<File>,
    pub version_number: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Add {
        place: InsertionPoint,
        addition: Box<Addition>,
    },
    AddNode {
        place: InsertionPoint,
        node: String,
        fields: Vec<(String, KdlValue)>,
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
        release: ProjectVersion,
    },
    ClearVersion {
        id: EntryId,
    },
    Pin {
        id: EntryId,
        release: ProjectVersion,
    },
    SetField {
        id: EntryId,
        name: String,
        value: Option<KdlValue>,
    },
}

impl Edit {
    pub fn surviving_entry(&self) -> Option<&EntryId> {
        match self {
            Self::Move { id, .. }
            | Self::SetSide { id, .. }
            | Self::SetVersion { id, .. }
            | Self::ClearVersion { id }
            | Self::Pin { id, .. }
            | Self::SetField { id, .. } => Some(id),
            Self::Add { .. } | Self::AddNode { .. } | Self::Remove { .. } => None,
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    #[error("that entry is gone")]
    NoSuchEntry,
    #[error("this format cannot do that here")]
    Unsupported,
    #[error("cannot move something into itself")]
    IntoItself,
    #[error("`{0}` already exists")]
    AlreadyExists(String),
    #[error("`{0}` was changed on disk in the same place, quit and open it again")]
    ChangedOnDisk(String),
    #[error("{0}")]
    Invalid(String),
}
