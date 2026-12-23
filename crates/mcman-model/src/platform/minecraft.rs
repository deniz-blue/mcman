use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{Platform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Minecraft)),
    "the Minecraft version; the newest one is picked and locked if left out",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinecraftPlatform {
    pub version: Option<String>,
}

impl MinecraftPlatform {
    pub fn version_in(platforms: &[Platform]) -> Option<&str> {
        platforms.iter().find_map(|platform| match platform {
            Platform::Minecraft(minecraft) => minecraft.version.as_deref(),
            _ => None,
        })
    }
}

impl KdlVariant for MinecraftPlatform {
    const TYPE_NAME: &'static str = "minecraft";
    const MEANING: &'static str = "the Minecraft version everything is picked for";
}

impl PlatformDependencies for MinecraftPlatform {
    const REQUIRES: &'static [&'static str] = &[];
    const ACCEPTS: &'static [&'static str] = &[];
}

impl KdlRead for MinecraftPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.property(&VERSION),
        }
    }
}

impl KdlWrite for MinecraftPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
    }
}
