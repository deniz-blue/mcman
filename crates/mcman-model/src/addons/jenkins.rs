use mcman_kdl::{EntryDescription, ValueKind};
use url::Url;

use crate::addons::AddonKind;
use crate::satisfies::exact_version;
use crate::value::ModelValue;

const URL: EntryDescription = EntryDescription::new("url", ValueKind::Url, "Jenkins server URL");
const JOB: EntryDescription = EntryDescription::new(
    "job",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Jenkins)),
    "Job name, or `folder/job`",
);
pub(super) const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Jenkins)),
    "Build number",
)
.with_default("Last successful build");
const ARTIFACT: EntryDescription = EntryDescription::new(
    "artifact",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Jenkins)),
    "File name, `*` matches anything. Required if the build has multiple files.",
)
.with_default("Only file in the build");

addon_source! {
    JenkinsAddon("jenkins", "Jenkins build artifacts") {
        url: String = required_argument_or_property(URL) => same,
        job: String = required_property(JOB) => same,
        build: Option<String> = property(BUILD) => exact,
        artifact: Option<String> = property(ARTIFACT) => glob,
    }
}

impl JenkinsAddon {
    pub fn page(&self) -> Option<Url> {
        if self.job.is_empty() {
            return None;
        }
        let server = self.url.trim_end_matches('/');
        let job = self.job.replace('/', "/job/");

        Url::parse(&format!("{server}/job/{job}/")).ok()
    }

    pub fn version_page(&self) -> Option<Url> {
        let build = exact_version(self.build.as_deref())?;

        Url::parse(&format!("{}{build}/", self.page()?)).ok()
    }
}
