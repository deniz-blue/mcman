use std::{fmt, str::FromStr};

use mcman_kdl::{AllowedValue, EntryDescription, ValueKind};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub(super) const CHANNEL: EntryDescription = EntryDescription::new(
    "channel",
    ValueKind::OneOf(&[
        AllowedValue::new(Channel::Release.name(), "releases only"),
        AllowedValue::new(Channel::Beta.name(), "latest beta or release"),
        AllowedValue::new(Channel::Alpha.name(), "latest of any kind"),
    ]),
    "Releases to take the latest of",
)
.with_default("release")
.instead_of("version");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Release,
    Beta,
    Alpha,
}

impl Channel {
    pub const ALL: [Self; 3] = [Self::Release, Self::Beta, Self::Alpha];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Beta => "beta",
            Self::Alpha => "alpha",
        }
    }

    pub fn meant_by_version(version: &str) -> Option<Self> {
        version
            .parse()
            .ok()
            .filter(|channel| *channel != Self::Release)
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("unknown channel `{name}`, expected `release`, `beta` or `alpha`")]
pub struct UnknownChannel {
    pub name: String,
}

impl FromStr for Channel {
    type Err = UnknownChannel;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|channel| channel.name() == text)
            .ok_or_else(|| UnknownChannel {
                name: text.to_owned(),
            })
    }
}
