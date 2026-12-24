use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::Spigot)),
    "BuildTools build number for `use buildtools`",
)
.with_default("Build for the Minecraft version");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpigotPlatform {
    pub build: Option<String>,
}

impl KdlVariant for SpigotPlatform {
    const TYPE_NAME: &'static str = "spigot";
    const MEANING: &'static str = "Spigot and Bukkit plugins";
}

impl PlatformDependencies for SpigotPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["spigot", "bukkit"];
}

impl KdlRead for SpigotPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for SpigotPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
