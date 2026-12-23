use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};

use crate::platform::PlatformDependencies;

use crate::platform::PlatformKind;
use crate::value::ModelValue;

const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::BungeeCord)),
    "the BungeeCord version",
);
const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::PlatformBuild(PlatformKind::BungeeCord)),
    "the BungeeCord build",
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BungeeCordPlatform {
    pub version: Option<String>,
    pub build: Option<String>,
}

impl KdlVariant for BungeeCordPlatform {
    const TYPE_NAME: &'static str = "bungeecord";
    const MEANING: &'static str = "the BungeeCord proxy, which needs no Minecraft version";
}

impl PlatformDependencies for BungeeCordPlatform {
    const REQUIRES: &'static [&'static str] = &[];
    const ACCEPTS: &'static [&'static str] = &["bungeecord"];
}

impl KdlRead for BungeeCordPlatform {
    fn read(reader: &mut Reader) -> Self {
        Self {
            version: reader.property(&VERSION),
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for BungeeCordPlatform {
    fn write(&self, node: &mut KdlNode) {
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
