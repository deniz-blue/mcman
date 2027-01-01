use mcman_kdl::{EntryDescription, ValueKind};

use crate::addons::{
    channel::{Channel, CHANNEL},
    version_request::VersionRequest,
    AddonKind,
};
use crate::value::ModelValue;

const PROJECT: EntryDescription = EntryDescription::new(
    "project",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::CurseForge)),
    "CurseForge project slug or ID",
);
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::CurseForge)),
    "File ID. The latest of the channel when missing or `latest`.",
)
.with_default("Latest version");

addon_source! {
    CurseForgeAddon("curseforge", "CurseForge project") {
        project: String = required_argument_or_property(PROJECT) => same,
        version: Option<String> = property(VERSION) => exact,
        channel: Option<Channel> = parsed_property(CHANNEL) => any,
    }
}

impl CurseForgeAddon {
    pub(super) fn on_page(path: &[&str]) -> Option<Self> {
        let ["minecraft", _, slug, rest @ ..] = path else {
            return None;
        };

        Some(Self {
            project: (*slug).to_owned(),
            version: match rest {
                ["files" | "download", file] if file.parse::<u64>().is_ok() => {
                    Some((*file).to_owned())
                }
                _ => None,
            },
            channel: None,
        })
    }

    pub fn version_request(&self) -> VersionRequest<'_> {
        VersionRequest::of(self.version.as_deref(), self.channel)
    }

    pub fn project_number(&self) -> Option<u64> {
        self.project.parse().ok()
    }

    pub fn file_number(&self) -> Option<u64> {
        self.version.as_deref()?.parse().ok()
    }
}
