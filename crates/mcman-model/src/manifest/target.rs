use std::{fmt::Display, path::PathBuf, str::FromStr};

use kdl::KdlNode;
use mcman_kdl::{
    AllowedValue, EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind,
};
use mcman_types::Side;
use miette::Diagnostic;
use thiserror::Error;

use crate::{manifest::PackFormat, value::SIDES};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub path: Option<PathBuf>,
    pub kind: TargetType,
}

impl KdlNamedNode for Target {
    const NODE_NAME: &'static str = "target";
    const MEANING: &'static str = "Output files in a specific format";
}

impl KdlRead for Target {
    fn read(reader: &mut Reader) -> Self {
        Self {
            name: reader
                .required_parsed_argument::<TargetName>(&TARGET_NAME)
                .map(|name| name.0)
                .unwrap_or_default(),
            path: reader.property(&OUTPUT).map(PathBuf::from),
            kind: KdlRead::read(reader),
        }
    }
}

impl KdlWrite for Target {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.name.as_str());
        if let Some(path) = &self.path {
            node.push((OUTPUT.name, path.to_string_lossy().as_ref()));
        }
        self.kind.write(node);
    }
}

pub struct TargetName(pub String);

#[derive(Debug, Error, Diagnostic)]
#[error(
    "target name `{name}` must start with a letter or digit and hold only letters, digits, `-`, `_` and `.`"
)]
#[diagnostic(code(mcman::invalid_target_name))]
pub struct InvalidTargetName {
    pub name: String,
}

impl FromStr for TargetName {
    type Err = InvalidTargetName;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let starts_plain = s.starts_with(|first: char| first.is_ascii_alphanumeric());
        let plain = s
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character));

        if starts_plain && plain {
            Ok(Self(s.to_owned()))
        } else {
            Err(InvalidTargetName { name: s.to_owned() })
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TargetType {
    #[default]
    Files,
    Client,
    Server,
    Packwiz {
        side: Side,
    },
    Mrpack,
    CurseForge,
    Packweave,
    // unsup's own manifest format (`NativeHandler` in unsup), not a packwiz pack with
    // `unsup.ini` beside it.
    Unsup,
}

pub(crate) const TARGET_NAME: EntryDescription =
    EntryDescription::new("target name", ValueKind::Text, "Target name");
const OUTPUT: EntryDescription = EntryDescription::new("path", ValueKind::Text, "Output folder")
    .with_default("Folder of the manifest");
const TYPE: EntryDescription = EntryDescription::new(
    "type",
    ValueKind::OneOf(TARGET_TYPES),
    "choose what to write",
)
.with_default("files");
const PACKWIZ_SIDE: EntryDescription = EntryDescription::new(
    "side",
    ValueKind::OneOf(SIDES),
    "Restrict to client or server",
)
.with_default("any");

const TARGET_TYPES: &[AllowedValue] = &[
    AllowedValue::new(TargetType::Files.type_name(), "All files"),
    AllowedValue::new(TargetType::Client.type_name(), "Client files"),
    AllowedValue::new(TargetType::Server.type_name(), "Server files"),
    AllowedValue::new(
        TargetType::Packwiz { side: Side::Both }.type_name(),
        "packwiz modpack",
    ),
    AllowedValue::new(TargetType::Mrpack.type_name(), "mrpack modpack"),
    AllowedValue::new(TargetType::CurseForge.type_name(), "CurseForge modpack"),
    AllowedValue::new(TargetType::Packweave.type_name(), "packweave modpack"),
    AllowedValue::new(TargetType::Unsup.type_name(), "unsup modpack"),
];

impl TargetType {
    pub const ALL: [Self; 8] = [
        Self::Files,
        Self::Client,
        Self::Server,
        Self::Packwiz { side: Side::Both },
        Self::Mrpack,
        Self::CurseForge,
        Self::Packweave,
        Self::Unsup,
    ];

    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Client => "client",
            Self::Server => "server",
            Self::Packwiz { .. } => "packwiz",
            Self::Mrpack => "mrpack",
            Self::CurseForge => "curseforge",
            Self::Packweave => "packweave",
            Self::Unsup => "unsup",
        }
    }

    pub fn is_pack(&self) -> bool {
        matches!(
            self,
            Self::Packwiz { .. } | Self::Mrpack | Self::CurseForge | Self::Packweave | Self::Unsup
        )
    }

    pub fn names_minecraft_version(&self) -> bool {
        matches!(
            self,
            Self::Packwiz { .. } | Self::Mrpack | Self::CurseForge | Self::Packweave
        )
    }

    pub fn side(&self) -> Side {
        match self {
            Self::Server => Side::Server,
            Self::Client | Self::CurseForge => Side::Client,
            Self::Packwiz { side } => *side,
            Self::Files | Self::Mrpack | Self::Packweave | Self::Unsup => Side::Both,
        }
    }
}

impl From<PackFormat> for TargetType {
    fn from(format: PackFormat) -> Self {
        match format {
            PackFormat::Packwiz => Self::Packwiz { side: Side::Both },
            PackFormat::Mrpack => Self::Mrpack,
            PackFormat::CurseForge => Self::CurseForge,
            PackFormat::Packweave => Self::Packweave,
        }
    }
}

impl KdlRead for TargetType {
    fn read(reader: &mut Reader) -> Self {
        let kind = reader.parsed_property(&TYPE).unwrap_or(Self::Files);
        let is_packwiz = matches!(kind, Self::Packwiz { .. });
        let packwiz = Self::Packwiz { side: Side::Both };
        let side = reader
            .only_with(&TYPE, packwiz.type_name(), is_packwiz, |reader| {
                reader.parsed_property(&PACKWIZ_SIDE)
            })
            .flatten();

        match kind {
            Self::Packwiz { .. } => Self::Packwiz {
                side: side.unwrap_or_default(),
            },
            kind => kind,
        }
    }
}

impl KdlWrite for TargetType {
    fn write(&self, node: &mut KdlNode) {
        if *self != Self::Files {
            node.push((TYPE.name, self.type_name()));
        }

        if let Self::Packwiz {
            side: side @ (Side::Client | Side::Server),
        } = self
        {
            node.push((PACKWIZ_SIDE.name, side.name()));
        }
    }
}

#[derive(Debug, Error, Diagnostic)]
#[error("unknown target type `{name}`, expected one of: {}", type_names())]
#[diagnostic(code(mcman::unknown_target_type))]
pub struct UnknownTargetType {
    pub name: String,
}

impl FromStr for TargetType {
    type Err = UnknownTargetType;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Ok(Self::Files);
        }

        Self::ALL
            .into_iter()
            .find(|kind| kind.type_name() == s)
            .ok_or_else(|| UnknownTargetType { name: s.to_owned() })
    }
}

impl Display for TargetType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.type_name())
    }
}

fn type_names() -> String {
    TargetType::ALL
        .iter()
        .map(TargetType::type_name)
        .collect::<Vec<_>>()
        .join(", ")
}
