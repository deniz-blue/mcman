use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Quilt)),
    "stay on one loader version",
)
.with_default("the newest");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuiltPlatform {
    pub loader: Option<String>,
}

impl KdlVariant for QuiltPlatform {
    const TYPE_NAME: &'static str = "quilt";
    const MEANING: &'static str = "picks mods made for Quilt and Fabric";
}

impl PlatformDependencies for QuiltPlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["quilt", "fabric"];
}

impl KdlRead for QuiltPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            loader: reader.property(&LOADER),
        }
    }
}

impl KdlWrite for QuiltPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
    }
}
