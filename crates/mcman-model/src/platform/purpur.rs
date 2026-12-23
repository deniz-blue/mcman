use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::Purpur)),
    "the server build",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PurpurPlatform {
    pub build: Option<String>,
}

impl KdlVariant for PurpurPlatform {
    const TYPE_NAME: &'static str = "purpur";
    const MEANING: &'static str =
        "a Purpur server, which also accepts Paper, Spigot and Bukkit plugins";
}

impl PlatformDependencies for PurpurPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["purpur", "paper", "spigot", "bukkit"];
}

impl KdlRead for PurpurPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for PurpurPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
