use std::{fmt, str::FromStr};

use kdl::KdlNode;
use mcman_kdl::{Choice, EntryDescription, KdlRead, KdlVariant, KdlWrite, Reader, ValueKind};
use thiserror::Error;

use crate::addons::AddonKind;
use crate::platform::PlatformKind;
use crate::value::ModelValue;

const SOFTWARE: EntryDescription = EntryDescription::new(
    "software",
    ValueKind::OneOf(&[
        Choice::new(ServerSoftware::Spigot.name(), "the Spigot server"),
        Choice::new(ServerSoftware::CraftBukkit.name(), "the CraftBukkit server"),
    ]),
    "Server to build",
)
.with_default("spigot");
const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::PlatformVersion(PlatformKind::Minecraft)),
    "Minecraft version",
)
.with_default("Minecraft version of the manifest");
pub(super) const BUILD: EntryDescription = EntryDescription::new(
    "build",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::BuildTools)),
    "BuildTools build number",
)
.with_default("Build for that version");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServerSoftware {
    #[default]
    Spigot,
    CraftBukkit,
}

impl ServerSoftware {
    pub const ALL: [Self; 2] = [Self::Spigot, Self::CraftBukkit];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Spigot => "spigot",
            Self::CraftBukkit => "craftbukkit",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Spigot => "Spigot",
            Self::CraftBukkit => "CraftBukkit",
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("unknown server `{name}`, expected `spigot` or `craftbukkit`")]
pub struct UnknownServerSoftware {
    pub name: String,
}

impl FromStr for ServerSoftware {
    type Err = UnknownServerSoftware;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|software| software.name() == text)
            .ok_or_else(|| UnknownServerSoftware {
                name: text.to_owned(),
            })
    }
}

impl fmt::Display for ServerSoftware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildToolsAddon {
    pub software: ServerSoftware,
    pub version: Option<String>,
    pub build: Option<String>,
}

impl KdlVariant for BuildToolsAddon {
    const TYPE_NAME: &'static str = "buildtools";
    const MEANING: &'static str = "Spigot or CraftBukkit server jar built with BuildTools";
}

impl KdlRead for BuildToolsAddon {
    fn read(reader: &mut Reader) -> Self {
        Self {
            software: reader.parsed_argument(&SOFTWARE).unwrap_or_default(),
            version: reader.property(&VERSION),
            build: reader.property(&BUILD),
        }
    }
}

impl KdlWrite for BuildToolsAddon {
    fn write(&self, node: &mut KdlNode) {
        if self.software != ServerSoftware::default() {
            node.push(self.software.name());
        }
        if let Some(version) = &self.version {
            node.push((VERSION.name, version.as_str()));
        }
        if let Some(build) = &self.build {
            node.push((BUILD.name, build.as_str()));
        }
    }
}
