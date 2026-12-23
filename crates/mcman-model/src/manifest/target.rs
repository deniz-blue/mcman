use std::{fmt::Display, path::PathBuf, str::FromStr};

use kdl::KdlNode;
use mcman_kdl::{Choice, EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind};
use mcman_types::Side;
use miette::Diagnostic;
use thiserror::Error;

use crate::value::SIDES;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub path: Option<PathBuf>,
    pub kind: TargetType,
}

impl KdlNamedNode for Target {
    const NODE_NAME: &'static str = "target";
    const MEANING: &'static str = "writes a folder or a modpack";
}

impl KdlRead for Target {
    fn read(reader: &mut Reader) -> Self {
        Self {
            name: reader
                .required_parsed_argument::<TargetName>(&TARGET_NAME)
                .map(|name| name.0)
                .unwrap_or_default(),
            path: reader.property(&OUTPUT).map(path_clean::clean),
            kind: KdlRead::read(reader),
        }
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
    Packweave,
    // unsup's own manifest format (`NativeHandler` in unsup), not a packwiz pack with
    // `unsup.ini` beside it.
    Unsup,
}

pub(crate) const TARGET_NAME: EntryDescription =
    EntryDescription::new("target name", ValueKind::Text, "name the target");
const OUTPUT: EntryDescription =
    EntryDescription::new("path", ValueKind::Text, "write into this folder")
        .with_default("the folder of mcman.kdl");
const TYPE: EntryDescription = EntryDescription::new(
    "type",
    ValueKind::OneOf(TARGET_TYPES),
    "choose what to write",
)
.with_default("files");
const PACKWIZ_SIDE: EntryDescription = EntryDescription::new(
    "side",
    ValueKind::OneOf(SIDES),
    "pack only the `client` or the `server` files",
)
.with_default("both");

const TARGET_TYPES: &[Choice] = &{
    let mut choices = [Choice::new("", ""); TargetType::ALL.len()];
    let mut index = 0;

    while index < choices.len() {
        let kind = TargetType::ALL[index];
        choices[index] = Choice::new(kind.type_name(), kind.meaning());
        index += 1;
    }

    choices
};

impl TargetType {
    pub const ALL: [Self; 7] = [
        Self::Files,
        Self::Client,
        Self::Server,
        Self::Packwiz { side: Side::Both },
        Self::Mrpack,
        Self::Packweave,
        Self::Unsup,
    ];

    pub const fn meaning(&self) -> &'static str {
        match self {
            Self::Files => "writes every file into the specified folder",
            Self::Client => "writes the client's files into the specified folder",
            Self::Server => "writes the server's files into the specified folder",
            Self::Packwiz { .. } => "writes a packwiz pack into the specified folder",
            Self::Mrpack => "writes an mrpack file into the specified folder",
            Self::Packweave => "writes a packweave pack into the specified folder",
            Self::Unsup => "writes an unsup pack into the specified folder",
        }
    }

    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Client => "client",
            Self::Server => "server",
            Self::Packwiz { .. } => "packwiz",
            Self::Mrpack => "mrpack",
            Self::Packweave => "packweave",
            Self::Unsup => "unsup",
        }
    }

    pub fn is_pack(&self) -> bool {
        matches!(
            self,
            Self::Packwiz { .. } | Self::Mrpack | Self::Packweave | Self::Unsup
        )
    }

    pub fn side(&self) -> Side {
        match self {
            Self::Server => Side::Server,
            Self::Client => Side::Client,
            Self::Packwiz { side } => *side,
            Self::Files | Self::Mrpack | Self::Packweave | Self::Unsup => Side::Both,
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
