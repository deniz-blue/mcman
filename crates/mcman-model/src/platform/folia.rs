use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::Folia)),
    "pick the build `use papermc folia` gets",
)
.with_default("the newest stable");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoliaPlatform {
    pub build: Option<String>,
}

impl KdlVariant for FoliaPlatform {
    const TYPE_NAME: &'static str = "folia";
    const MEANING: &'static str = "picks plugins made for Folia";
}

impl PlatformDependencies for FoliaPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["folia"];
}

impl KdlRead for FoliaPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for FoliaPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
