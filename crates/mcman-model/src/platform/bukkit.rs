use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::Bukkit)),
    "does nothing yet",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BukkitPlatform {
    pub build: Option<String>,
}

impl KdlVariant for BukkitPlatform {
    const TYPE_NAME: &'static str = "bukkit";
    const MEANING: &'static str = "picks plugins made for Bukkit";
}

impl PlatformDependencies for BukkitPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["bukkit"];
}

impl KdlRead for BukkitPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for BukkitPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
