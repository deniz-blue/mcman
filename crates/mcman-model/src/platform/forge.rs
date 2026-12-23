use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Forge)),
    "the Forge version; the newest one is picked and locked if left out",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgePlatform {
    pub loader: Option<String>,
}

impl KdlVariant for ForgePlatform {
    const TYPE_NAME: &'static str = "forge";
    const MEANING: &'static str = "the Forge mod loader";
}

impl PlatformDependencies for ForgePlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["forge"];
}

impl KdlRead for ForgePlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            loader: reader.property(&LOADER),
        }
    }
}

impl KdlWrite for ForgePlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
    }
}
