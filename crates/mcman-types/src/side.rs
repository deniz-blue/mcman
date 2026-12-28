use std::{fmt::Display, str::FromStr};

use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Client,
    // Quilt's name for it.
    #[serde(alias = "dedicated_server")]
    Server,
    // Prism writes an empty side into the metafiles in its `.index` folders.
    #[default]
    #[serde(alias = "")]
    Both,
}

impl Side {
    pub const ALL: [Self; 3] = [Self::Client, Self::Server, Self::Both];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Server => "server",
            Self::Both => "both",
        }
    }

    pub fn overlaps(self, other: Side) -> bool {
        self == other || self == Self::Both || other == Self::Both
    }
}

#[derive(Debug, Error, Diagnostic)]
#[error("unknown side `{name}`, expected one of: client, server, both")]
#[diagnostic(code(mcman::unknown_side))]
pub struct UnknownSide {
    pub name: String,
}

impl FromStr for Side {
    type Err = UnknownSide;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|side| side.name() == s)
            .ok_or_else(|| UnknownSide { name: s.to_owned() })
    }
}

impl Display for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
