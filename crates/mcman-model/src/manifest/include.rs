use std::fmt;

use kdl::KdlNode;
use mcman_io::{checksum::Checksums, location::Location};
use mcman_kdl::{
    kdl_variants, push_child, ChildNode, Choice, EntryDescription, KdlMaybeRead, KdlNamedNode,
    KdlRead, KdlVariant, KdlWrite, Reader, ValueKind,
};

use crate::{addons::AddonSource, manifest::EntryKind};

const PACK_FORMAT: EntryDescription =
    EntryDescription::new("pack format", ValueKind::Variant, "the format of the pack");
const LOCATION: EntryDescription = EntryDescription::new(
    "pack location",
    ValueKind::Location,
    "Modpack path or URL, unless a `use` inside names the pack",
);
const EXCLUDED_BY: EntryDescription = EntryDescription::new(
    "excluded by",
    ValueKind::OneOf(&[
        Choice::new(Exclude::MODRINTH, "a Modrinth project of the pack"),
        Choice::new(Exclude::CURSEFORGE, "a CurseForge project of the pack"),
        Choice::new(Exclude::FILE, "files by where they're installed"),
    ]),
    "What names the thing to leave out",
);
const EXCLUDED: EntryDescription = EntryDescription::new(
    "excluded",
    ValueKind::Text,
    "Project slug, or install path with `*`",
);

kdl_variants! {
    Include(PackFormat) reads PACK_FORMAT {
        Mrpack => MrpackInclude,
        CurseForge => CurseForgeInclude,
        Packwiz => PackwizInclude,
        Packweave => PackweaveInclude,
    }
}

impl KdlNamedNode for Include {
    const NODE_NAME: &'static str = "include";
    const MEANING: &'static str = "Include a modpack";
}

impl PackFormat {
    pub fn holding(self, pack: IncludedPack) -> Include {
        match self {
            Self::Mrpack => Include::Mrpack(MrpackInclude(pack)),
            Self::CurseForge => Include::CurseForge(CurseForgeInclude(pack)),
            Self::Packwiz => Include::Packwiz(PackwizInclude(pack)),
            Self::Packweave => Include::Packweave(PackweaveInclude(pack)),
        }
    }

    pub const fn pack_with_article(self) -> &'static str {
        match self {
            Self::Mrpack => "an mrpack",
            Self::CurseForge => "a CurseForge pack",
            Self::Packwiz => "a packwiz pack",
            Self::Packweave => "a packweave pack",
        }
    }
}

impl Include {
    pub fn pack(&self) -> &IncludedPack {
        match self {
            Self::Mrpack(include) => &include.0,
            Self::CurseForge(include) => &include.0,
            Self::Packwiz(include) => &include.0,
            Self::Packweave(include) => &include.0,
        }
    }

    pub fn label(&self) -> String {
        match &self.pack().from {
            IncludedFrom::Location(location) => {
                let unpinned = IncludedPack::at(location.clone());

                EntryKind::Include.label(&self.kind().holding(unpinned))
            }
            IncludedFrom::Use(source) => format!(
                "{} {{ {} }}",
                EntryKind::Include.label(&self.type_name()),
                EntryKind::Use.label(source),
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncludedPack {
    pub from: IncludedFrom,
    pub checksums: Option<Checksums>,
    pub excludes: Vec<Exclude>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IncludedFrom {
    Location(Location),
    Use(Box<AddonSource>),
}

#[derive(Default)]
struct IncludeChildren {
    uses: Vec<AddonSource>,
    excludes: Vec<Exclude>,
}

const INCLUDE_CHILDREN: &[ChildNode<IncludeChildren>] = &[
    ChildNode::maybe::<AddonSource>(|children, node, errors| {
        let mut reader = Reader::new(node, errors);
        let source = AddonSource::read_with(&mut reader);
        reader.reject_unread();
        children.uses.extend(source);
    }),
    ChildNode::of::<Exclude>(|children, node, errors| {
        children.excludes.push(Exclude::read_node(node, errors));
    }),
];

impl IncludedPack {
    pub fn at(location: Location) -> Self {
        Self {
            from: IncludedFrom::Location(location),
            checksums: None,
            excludes: Vec::new(),
        }
    }

    pub fn location(&self) -> Option<Location> {
        match &self.from {
            IncludedFrom::Location(location) => Some(location.clone()),
            IncludedFrom::Use(source) => match source.as_ref() {
                AddonSource::File(file) => Some(Location::Path(file.from.clone())),
                _ => None,
            },
        }
    }

    fn read(reader: &mut Reader) -> Self {
        let mut children = IncludeChildren::default();
        reader.children_by(&mut children, INCLUDE_CHILDREN);
        let location = reader
            .argument_needed_when(&LOCATION, children.uses.is_empty())
            .map(Location::from);
        let checksums = Checksums::read_with(reader);

        if children.uses.len() > 1 {
            reader.reject("an include takes one `use`".to_owned());
        }
        let from = match (location, children.uses.into_iter().next()) {
            (Some(location), None) => IncludedFrom::Location(location),
            (None, Some(source)) => IncludedFrom::Use(Box::new(source)),
            (Some(location), Some(_)) => {
                reader.reject("give the pack as a path or URL, or as a `use`, not both".to_owned());
                IncludedFrom::Location(location)
            }
            (None, None) => {
                reader.reject("an include needs a path, a URL or a `use`".to_owned());
                IncludedFrom::Location(Location::from(String::new()))
            }
        };

        Self {
            from,
            checksums,
            excludes: children.excludes,
        }
    }

    fn write(&self, node: &mut KdlNode) {
        if let IncludedFrom::Location(location) = &self.from {
            node.push(location.to_string());
        }
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
        if let IncludedFrom::Use(source) = &self.from {
            push_child(node, source.to_named_kdl());
        }
        for exclude in &self.excludes {
            push_child(node, exclude.to_named_kdl());
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exclude {
    Modrinth(String),
    CurseForge(String),
    File(String),
}

impl Exclude {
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
    const MEANING: &'static str = "leaves something of the pack out";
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MrpackInclude(pub IncludedPack);

impl KdlVariant for MrpackInclude {
    const TYPE_NAME: &'static str = "mrpack";
    const MEANING: &'static str = "Modrinth modpack (mrpack)";
}

impl KdlRead for MrpackInclude {
    fn read(reader: &mut Reader) -> Self {
        Self(IncludedPack::read(reader))
    }
}

impl KdlWrite for MrpackInclude {
    fn write(&self, node: &mut KdlNode) {
        self.0.write(node);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurseForgeInclude(pub IncludedPack);

impl KdlVariant for CurseForgeInclude {
    const TYPE_NAME: &'static str = "curseforge";
    const MEANING: &'static str = "CurseForge modpack";
}

impl KdlRead for CurseForgeInclude {
    fn read(reader: &mut Reader) -> Self {
        Self(IncludedPack::read(reader))
    }
}

impl KdlWrite for CurseForgeInclude {
    fn write(&self, node: &mut KdlNode) {
        self.0.write(node);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackwizInclude(pub IncludedPack);

impl KdlVariant for PackwizInclude {
    const TYPE_NAME: &'static str = "packwiz";
    const MEANING: &'static str = "packwiz modpack";
}

impl KdlRead for PackwizInclude {
    fn read(reader: &mut Reader) -> Self {
        Self(IncludedPack::read(reader))
    }
}

impl KdlWrite for PackwizInclude {
    fn write(&self, node: &mut KdlNode) {
        self.0.write(node);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackweaveInclude(pub IncludedPack);

impl KdlVariant for PackweaveInclude {
    const TYPE_NAME: &'static str = "packweave";
    const MEANING: &'static str = "packweave modpack";
}

impl KdlRead for PackweaveInclude {
    fn read(reader: &mut Reader) -> Self {
        Self(IncludedPack::read(reader))
    }
}

impl KdlWrite for PackweaveInclude {
    fn write(&self, node: &mut KdlNode) {
        self.0.write(node);
    }
}
