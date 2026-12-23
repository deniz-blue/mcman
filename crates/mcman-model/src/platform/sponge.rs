use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::{minecraft::MinecraftPlatform, PlatformDependencies, DOES_NOTHING_YET};

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const API: EntryDescription = EntryDescription::new(
    "api",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Sponge)),
    DOES_NOTHING_YET,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpongePlatform {
    pub api: Option<String>,
}

impl KdlVariant for SpongePlatform {
    const TYPE_NAME: &'static str = "sponge";
    const MEANING: &'static str = "Sponge plugins";
}

impl PlatformDependencies for SpongePlatform {
    const REQUIRES: &'static [&'static str] = &[MinecraftPlatform::TYPE_NAME];
    const ACCEPTS: &'static [&'static str] = &["sponge"];
}

impl KdlRead for SpongePlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            api: reader.property(&API),
        }
    }
}

impl KdlWrite for SpongePlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(api) = &self.api {
            node.push((API.name, api.as_str()));
        }
    }
}
