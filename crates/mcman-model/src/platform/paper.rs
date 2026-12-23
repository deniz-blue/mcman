use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::Paper)),
    "Build number for `use papermc paper`",
)
.with_default("Latest stable version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaperPlatform {
    pub build: Option<String>,
}

impl KdlVariant for PaperPlatform {
    const TYPE_NAME: &'static str = "paper";
    const MEANING: &'static str = "Paper, Spigot and Bukkit plugins";
}

impl PlatformDependencies for PaperPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["paper", "spigot", "bukkit"];
}

impl KdlRead for PaperPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for PaperPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
