use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::addons::AddonKind;
use crate::value::ModelValue;

const URL: EntryDescription =
    EntryDescription::new("url", ValueKind::Url, "give the Jenkins server's address");
const JOB: EntryDescription = EntryDescription::new(
    "job",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Jenkins)),
    "name the job, `folder/job` for one inside folders",
);
pub(super) const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Jenkins)),
    "use one build number",
)
.with_default("the last successful build");
const ARTIFACT: EntryDescription = EntryDescription::new(
    "artifact",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::Jenkins)),
    "pick the file by name, `*` works. Needed when a build has more than one",
)
.with_default("the build's only file");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JenkinsAddon {
    pub url: String,
    pub job: String,
    pub build: Option<String>,
    pub artifact: Option<String>,
}

impl KdlVariant for JenkinsAddon {
    const TYPE_NAME: &'static str = "jenkins";
    const MEANING: &'static str = "adds a file from a Jenkins build";
}

impl KdlRead for JenkinsAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument_or_property(&URL),
            job: reader.required_property(&JOB),
            build: reader.property(&BUILD),
            artifact: reader.property(&ARTIFACT),
        }
    }
}

impl KdlWrite for JenkinsAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        node.push((JOB.name, self.job.as_str()));
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
        if let Some(artifact) = &self.artifact {
            node.push((ARTIFACT.name, artifact.as_str()));
        }
    }
}
