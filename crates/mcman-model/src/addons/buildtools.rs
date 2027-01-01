use mcman_kdl::{AllowedValue, EntryDescription, ValueKind};
use thiserror::Error;

use crate::addons::AddonKind;
use crate::platform::PlatformKind;
use crate::value::ModelValue;

const SOFTWARE: EntryDescription = EntryDescription::new(
    "software",
    ValueKind::OneOf(&[
        AllowedValue::new(ServerSoftware::Spigot.into_str(), "the Spigot server"),
        AllowedValue::new(
            ServerSoftware::CraftBukkit.into_str(),
            "the CraftBukkit server",
        ),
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

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    strum::Display,
    strum::EnumString,
    strum::IntoStaticStr,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
#[strum(
    serialize_all = "lowercase",
    const_into_str,
    parse_err_ty = UnknownServerSoftware,
    parse_err_fn = UnknownServerSoftware::new
)]
pub enum ServerSoftware {
    #[default]
    Spigot,
    CraftBukkit,
}

impl ServerSoftware {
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

impl UnknownServerSoftware {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

addon_source! {
    BuildToolsAddon("buildtools", "Spigot or CraftBukkit server jar built with BuildTools") {
        software: ServerSoftware = default_argument(SOFTWARE),
        version: Option<String> = property(VERSION),
        build: Option<String> = property(BUILD),
    }
}
