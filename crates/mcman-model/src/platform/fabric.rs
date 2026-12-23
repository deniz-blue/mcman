use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Fabric)),
    "stay on one loader version",
)
.with_default("the newest");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabricPlatform {
    pub loader: Option<String>,
}

impl KdlVariant for FabricPlatform {
    const TYPE_NAME: &'static str = "fabric";
    const MEANING: &'static str = "picks mods made for Fabric";
}

impl PlatformDependencies for FabricPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["fabric"];
}

impl KdlRead for FabricPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            loader: reader.property(&LOADER),
        }
    }
}

impl KdlWrite for FabricPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
    }
}
