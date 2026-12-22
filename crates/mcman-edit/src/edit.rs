use mcman_types::Side;
use thiserror::Error;

use crate::EntryId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Into(EntryId),
    After(EntryId),
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version_id: String,
    pub version_number: String,
    pub file_name: String,
    pub url: String,
    pub sha512: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAddon {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub side: Option<Side>,
    pub folder: &'static str,
    pub loader: Option<String>,
    pub channel: Option<String>,
    pub release: Release,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Add { place: Place, addon: NewAddon },
    Remove { id: EntryId },
    Move { id: EntryId, place: Place },
    SetSide { id: EntryId, side: Option<Side> },
    SetVersion { id: EntryId, release: Release },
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
