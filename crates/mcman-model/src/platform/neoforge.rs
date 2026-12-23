use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const LOADER: EntryDescription = EntryDescription::new(
    "loader",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::NeoForge)),
    "the NeoForge version; the newest one is picked and locked if left out",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeoForgePlatform {
    pub loader: Option<String>,
}

impl KdlVariant for NeoForgePlatform {
    const TYPE_NAME: &'static str = "neoforge";
    const MEANING: &'static str = "the NeoForge mod loader";
}

impl PlatformDependencies for NeoForgePlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["neoforge"];
}

impl KdlRead for NeoForgePlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            loader: reader.property(&LOADER),
        }
    }
}

impl KdlWrite for NeoForgePlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(loader) = &self.loader {
            node.push((LOADER.name, loader.as_str()));
        }
    }
}
