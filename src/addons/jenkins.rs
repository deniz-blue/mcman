use kdl::KdlNode;

use crate::core::kdl::{KdlRead, KdlVariant, KdlWrite, Reader};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JenkinsAddon {
    pub url: String,
    pub job: String,
    pub build: Option<String>,
    pub artifact: Option<String>,
}

impl KdlVariant for JenkinsAddon {
    const TYPE_NAME: &'static str = "jenkins";
}

impl KdlRead for JenkinsAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            url: reader.required_argument_or_property("url"),
            job: reader.required_property("job"),
            build: reader.property("build"),
            artifact: reader.property("artifact"),
        }
    }
}

impl KdlWrite for JenkinsAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        node.push(("job", self.job.as_str()));
        if let Some(build) = &self.build {
            node.push(("build", build.as_str()));
        }
        if let Some(artifact) = &self.artifact {
            node.push(("artifact", artifact.as_str()));
        }
    }
}
