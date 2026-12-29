use std::{fmt, str::FromStr};

use mcman_kdl::{Choice, EntryDescription, ValueKind};
use thiserror::Error;

use crate::addons::AddonKind;
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::PaperMc)),
    "PaperMC project: `paper`, `folia`, `velocity` or `waterfall`",
);
const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::PaperMc)),
    "Project version",
)
.with_default("Minecraft version, or latest for Velocity");
pub(super) const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::AddonBuild(AddonKind::PaperMc)),
    "Build number",
)
.with_default("Latest build of the channel");
const CHANNEL: EntryDescription = EntryDescription::new(
    "channel",
    ValueKind::OneOf(&[
        Choice::new(BuildChannel::Stable.name(), "stable builds only"),
        Choice::new(BuildChannel::Beta.name(), "beta and stable builds"),
        Choice::new(BuildChannel::Alpha.name(), "any build"),
    ]),
    "Builds to take the latest of, without `build`",
)
.with_default("stable");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildChannel {
    #[default]
    Stable,
    Beta,
    Alpha,
}

impl BuildChannel {
    pub const ALL: [Self; 3] = [Self::Stable, Self::Beta, Self::Alpha];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Alpha => "alpha",
        }
    }
}

impl fmt::Display for BuildChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("unknown channel `{name}`, expected `stable`, `beta` or `alpha`")]
pub struct UnknownBuildChannel {
    pub name: String,
}

impl FromStr for BuildChannel {
    type Err = UnknownBuildChannel;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|channel| channel.name() == text)
            .ok_or_else(|| UnknownBuildChannel {
                name: text.to_owned(),
            })
    }
}

addon_source! {
    PaperMcAddon("papermc", "PaperMC projects: Paper, Folia or Velocity") {
        project: String = required_argument_or_property(PROJECT),
        version: Option<String> = property(VERSION),
        build: Option<String> = property(BUILD),
        channel: Option<BuildChannel> = parsed_property(CHANNEL),
    }
}
