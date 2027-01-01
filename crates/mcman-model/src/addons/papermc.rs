use mcman_kdl::{AllowedValue, EntryDescription, ValueKind};
use url::Url;

use crate::addons::{channel::Channel, AddonKind};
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
        AllowedValue::new(Channel::Release.name(), "release builds only"),
        AllowedValue::new(Channel::Beta.name(), "beta and release builds"),
        AllowedValue::new(Channel::Alpha.name(), "any build"),
    ]),
    "Builds to take the latest of, without `build`",
)
.with_default("release");

addon_source! {
    PaperMcAddon("papermc", "PaperMC projects: Paper, Folia or Velocity") {
        project: String = required_argument_or_property(PROJECT) => same,
        version: Option<String> = property(VERSION) => exact,
        build: Option<String> = property(BUILD) => exact,
        channel: Option<Channel> = parsed_property(CHANNEL) => any,
    }
}

impl PaperMcAddon {
    pub fn title(&self) -> String {
        let mut letters = self.project.chars();

        letters
            .next()
            .map(|first| first.to_uppercase().chain(letters).collect())
            .unwrap_or_default()
    }

    pub fn page(&self) -> Option<Url> {
        Url::parse(&format!("https://papermc.io/software/{}", self.project)).ok()
    }
}
