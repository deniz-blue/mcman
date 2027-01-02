use std::fmt;

use kdl::KdlNode;
use mcman_io::relative_path::RelativePath;
use mcman_kdl::{
    push_child, push_property, AllowedValue, ChildNode, DescribedEntry, EntryDescription,
    KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, NodeDescription, Position, Reader, ValueKind,
};

use crate::{
    addons::{AddonKind, AddonSource},
    lockfile::line_of,
};

mod refused;

use refused::{refuse_old_form, refuse_source, Misplaced};

const PACK_PATH: EntryDescription = EntryDescription::new(
    "path",
    ValueKind::Text,
    "Where the pack is in the git repository or folder",
)
.with_default("`pack.toml` or `modpack.json` at the top");
const EXCLUDED_BY: EntryDescription = EntryDescription::new(
    "excluded by",
    ValueKind::OneOf(&[
        AllowedValue::new(Exclude::MODRINTH, "a Modrinth project of the pack"),
        AllowedValue::new(Exclude::CURSEFORGE, "a CurseForge project of the pack"),
        AllowedValue::new(Exclude::FILE, "files by where they're installed"),
    ]),
    "What names the thing to leave out",
);
const EXCLUDED: EntryDescription = EntryDescription::new(
    "excluded",
    ValueKind::Text,
    "Project slug, or install path with `*`",
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackFormat {
    Mrpack,
    CurseForge,
    Packwiz,
    Packweave,
}

impl PackFormat {
    pub const fn pack_with_article(self) -> &'static str {
        match self {
            Self::Mrpack => "an mrpack",
            Self::CurseForge => "a CurseForge pack",
            Self::Packwiz => "a packwiz pack",
            Self::Packweave => "a packweave pack",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Include {
    pub source: AddonSource,
    pub path_in_folder: RelativePath,
    pub excludes: Vec<Exclude>,
}

impl KdlNamedNode for Include {
    const NODE_NAME: &'static str = "include";
    const MEANING: &'static str = "Include a modpack";
}

const INCLUDE_CHILDREN: &[ChildNode<Vec<Exclude>>] =
    &[ChildNode::of::<Exclude>(|excludes, node, errors| {
        excludes.push(Exclude::read_node(node, errors));
    })];

impl KdlMaybeRead for Include {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        if refuse_old_form(reader) || refuse_source(reader) {
            return None;
        }
        let misplaced = Misplaced::claim(reader);
        let source = AddonSource::read_with(reader);
        reader.variants(describe_sources);
        let path_in_folder = match source {
            Some(AddonSource::Folder(_)) => reader.parsed_property(&PACK_PATH),
            _ => None,
        };
        let mut excludes = Vec::new();
        reader.children_by(&mut excludes, INCLUDE_CHILDREN);
        let include = Self {
            source: source?,
            path_in_folder: path_in_folder.unwrap_or_default(),
            excludes,
        };

        misplaced.refuse(reader, include)
    }
}

fn describe_sources() -> Vec<NodeDescription> {
    AddonKind::ALL
        .iter()
        .zip(AddonSource::describe_variants())
        .filter(|(kind, _)| kind.gives_modpacks())
        .map(|(kind, mut source)| {
            if matches!(kind, AddonKind::Git | AddonKind::Folder) {
                source
                    .entries
                    .retain(|described| described.entry.name != PACK_PATH.name);
                source.entries.push(DescribedEntry {
                    entry: &PACK_PATH,
                    position: Position::Property,
                    required: false,
                    only_with: None,
                });
            }

            source
        })
        .collect()
}

impl KdlWrite for Include {
    fn write(&self, node: &mut KdlNode) {
        self.source.write(node);
        if self.source.kind() == AddonKind::Folder {
            let path = (!self.path_in_folder.is_root()).then(|| self.path_in_folder.to_string());
            push_property(node, &PACK_PATH, path);
        }
        for exclude in &self.excludes {
            push_child(node, exclude.to_named_kdl());
        }
    }
}

impl Include {
    pub fn of(source: AddonSource) -> Self {
        Self {
            source,
            path_in_folder: RelativePath::root(),
            excludes: Vec::new(),
        }
    }

    pub fn label(&self) -> String {
        let unexcluded = Self {
            excludes: Vec::new(),
            ..self.clone()
        };
        let mut node = KdlNode::new(Self::NODE_NAME);
        unexcluded.write(&mut node);

        line_of(&node)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Exclude {
    Modrinth(String),
    CurseForge(String),
    File(String),
}

impl Exclude {
    pub fn needs_lookup(&self) -> bool {
        match self {
            Self::Modrinth(_) => true,
            Self::CurseForge(project) => project.parse::<u64>().is_err(),
            Self::File(_) => false,
        }
    }

    const MODRINTH: &'static str = "modrinth";
    const CURSEFORGE: &'static str = "curseforge";
    const FILE: &'static str = "file";

    fn kind_and_name(&self) -> (&'static str, &str) {
        match self {
            Self::Modrinth(project) => (Self::MODRINTH, project),
            Self::CurseForge(project) => (Self::CURSEFORGE, project),
            Self::File(pattern) => (Self::FILE, pattern),
        }
    }
}

impl fmt::Display for Exclude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (kind, name) = self.kind_and_name();

        write!(f, "{} {kind} {name}", Self::NODE_NAME)
    }
}

impl KdlNamedNode for Exclude {
    const NODE_NAME: &'static str = "exclude";
    const MEANING: &'static str = "Leaves something of the pack out";
}

impl KdlRead for Exclude {
    fn read(reader: &mut Reader) -> Self {
        let kind = reader.required_argument(&EXCLUDED_BY);
        let name = reader.required_argument(&EXCLUDED);

        match kind.as_str() {
            Self::MODRINTH => Self::Modrinth(name),
            Self::CURSEFORGE => Self::CurseForge(name),
            Self::FILE => Self::File(name),
            other => {
                if !other.is_empty() {
                    reader.reject(format!(
                        "unknown `{other}`, expected `modrinth`, `curseforge` or `file`"
                    ));
                }
                Self::File(name)
            }
        }
    }
}

impl KdlWrite for Exclude {
    fn write(&self, node: &mut KdlNode) {
        let (kind, name) = self.kind_and_name();
        node.push(kind);
        node.push(name);
    }
}
