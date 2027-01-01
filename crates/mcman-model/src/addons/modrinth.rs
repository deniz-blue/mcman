use mcman_kdl::{EntryDescription, ValueKind};
use url::Url;

use crate::addons::{
    channel::{Channel, CHANNEL},
    version_request::VersionRequest,
    AddonKind, AddonSource,
};
use crate::value::ModelValue;
use crate::version::exact_version;

pub fn looks_like_version_id(pin: &str) -> bool {
    pin.len() == 8
        && pin.chars().all(|c| c.is_ascii_alphanumeric())
        && pin.chars().any(|c| c.is_ascii_alphabetic())
}

const ID: EntryDescription = EntryDescription::new(
    "id",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Modrinth)),
    "Modrinth project slug or ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Modrinth)),
    "Version name or ID. The latest of the channel when missing or `latest`.",
)
.with_default("Latest version");
const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::ModLoader),
    "Override platform filtering",
)
.with_default("auto");
const FILES: EntryDescription = EntryDescription::new(
    "files",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Modrinth)),
    "Override picked file",
)
.with_default("default");

addon_source! {
    ModrinthAddon("modrinth", "A Modrinth project") {
        id: String = required_argument_or_property(ID),
        version: Option<String> = property(VERSION),
        channel: Option<Channel> = parsed_property(CHANNEL),
        loader: Option<String> = property(LOADER),
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<String> = list_property(FILES),
    }
}

impl ModrinthAddon {
    pub fn new(id: impl Into<String>, version: Option<String>) -> Self {
        Self {
            id: id.into(),
            version,
            channel: None,
            loader: None,
            files: Vec::new(),
        }
    }

    pub(super) fn on_page(path: &[&str]) -> Option<Self> {
        let ["mod" | "plugin" | "resourcepack" | "shader" | "datapack" | "modpack" | "project", project, rest @ ..] =
            path
        else {
            return None;
        };

        Some(Self::new(
            *project,
            match rest {
                ["version", version] => Some((*version).to_owned()),
                _ => None,
            },
        ))
    }

    pub fn of_file_url(url: &str) -> Option<Self> {
        let AddonSource::Modrinth(addon) = url.parse().ok()? else {
            return None;
        };
        let names_the_version = addon.version.as_deref().is_some_and(looks_like_version_id);

        names_the_version.then_some(addon)
    }

    pub(super) fn on_cdn(path: &[&str]) -> Option<Self> {
        let ["data", project, "versions", version, _] = path else {
            return None;
        };

        Some(Self::new(*project, Some((*version).to_owned())))
    }

    pub fn page(&self) -> Option<Url> {
        Url::parse(&format!("https://modrinth.com/project/{}", self.id)).ok()
    }

    pub fn version_page(&self) -> Option<Url> {
        let version = exact_version(self.version.as_deref())?;

        Url::parse(&format!("{}/version/{version}", self.page()?)).ok()
    }

    pub fn version_request(&self) -> VersionRequest<'_> {
        VersionRequest::of(self.version.as_deref(), self.channel)
    }
}
