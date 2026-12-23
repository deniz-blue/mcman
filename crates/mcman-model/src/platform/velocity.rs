use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::PlatformDependencies;

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Velocity)),
    "Version for `use papermc velocity`",
)
.with_default("Latest version");
const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::Velocity)),
    "Build number for `use papermc velocity`",
)
.with_default("Latest stable version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VelocityPlatform {
    pub version: Option<String>,
    pub build: Option<String>,
}

impl KdlVariant for VelocityPlatform {
    const TYPE_NAME: &'static str = "velocity";
    const MEANING: &'static str = "Velocity plugins";
}

impl PlatformDependencies for VelocityPlatform {
    const REQUIRES: &'static [&'static str] = &[];
    const ACCEPTS: &'static [&'static str] = &["velocity"];
}

impl KdlRead for VelocityPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.property(&VERSION),
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for VelocityPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
