use mcman_kdl::{
    write_entries, DescribedEntry, EntryDescription, KdlMaybeRead, KdlNamedNode, KdlNode, KdlWrite,
    NodeDescription, Position, Reader, ValueKind,
};

use crate::{value::ModelValue, version::exact_version};

const PLATFORM_TYPE: EntryDescription = EntryDescription::new(
    "platform",
    ValueKind::Variant,
    "which game, loader or server software",
);

pub const DOES_NOTHING_YET: &str = "Not used yet";
const NEEDS_MINECRAFT: &[&str] = &["minecraft"];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlatformKind {
    Minecraft,
    Bukkit,
    Spigot,
    Paper,
    Purpur,
    Folia,
    Sponge,
    Velocity,
    BungeeCord,
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

struct PlatformFacts {
    type_name: &'static str,
    title: &'static str,
    meaning: &'static str,
    requires: &'static [&'static str],
    accepts: &'static [&'static str],
    version: Option<EntryDescription>,
    build: Option<EntryDescription>,
}

const fn property(
    name: &'static str,
    values: &'static ModelValue,
    meaning: &'static str,
) -> EntryDescription {
    EntryDescription::new(name, ValueKind::Domain(values), meaning)
}

macro_rules! platforms {
    ($($kind:ident: $facts:expr,)*) => {
        impl PlatformKind {
            pub const ALL: &[Self] = &[$(Self::$kind,)*];

            const fn facts(self) -> &'static PlatformFacts {
                use ModelValue::{PlatformBuild as Build, PlatformVersion as Version};
                use PlatformKind::*;

                match self {
                    $(Self::$kind => const { &$facts },)*
                }
            }
        }
    };
}

platforms! {
    Minecraft: PlatformFacts {
        type_name: "minecraft",
        title: "Minecraft",
        meaning: "Minecraft version",
        requires: &[],
        accepts: &[],
        version: Some(property("version", &Version(Minecraft), "Minecraft version")
            .with_default("Latest release")),
        build: None,
    },
    Bukkit: PlatformFacts {
        type_name: "bukkit",
        title: "Bukkit",
        meaning: "Bukkit plugins",
        requires: NEEDS_MINECRAFT,
        accepts: &["bukkit"],
        version: None,
        build: Some(property("build", &Build(Bukkit), DOES_NOTHING_YET)),
    },
    Spigot: PlatformFacts {
        type_name: "spigot",
        title: "Spigot",
        meaning: "Spigot and Bukkit plugins",
        requires: NEEDS_MINECRAFT,
        accepts: &["spigot", "bukkit"],
        version: None,
        build: Some(
            property("build", &Build(Spigot), "BuildTools build number for `use buildtools`")
                .with_default("Build for the Minecraft version"),
        ),
    },
    Paper: PlatformFacts {
        type_name: "paper",
        title: "Paper",
        meaning: "Paper, Spigot and Bukkit plugins",
        requires: NEEDS_MINECRAFT,
        accepts: &["paper", "spigot", "bukkit"],
        version: None,
        build: Some(property("build", &Build(Paper), "Build number for `use papermc paper`")
            .with_default("Latest release build")),
    },
    Purpur: PlatformFacts {
        type_name: "purpur",
        title: "Purpur",
        meaning: "Purpur, Paper, Spigot and Bukkit plugins",
        requires: NEEDS_MINECRAFT,
        accepts: &["purpur", "paper", "spigot", "bukkit"],
        version: None,
        build: Some(property("build", &Build(Purpur), DOES_NOTHING_YET)),
    },
    Folia: PlatformFacts {
        type_name: "folia",
        title: "Folia",
        meaning: "Folia plugins",
        requires: NEEDS_MINECRAFT,
        accepts: &["folia"],
        version: None,
        build: Some(property("build", &Build(Folia), "Build number for `use papermc folia`")
            .with_default("Latest release build")),
    },
    Sponge: PlatformFacts {
        type_name: "sponge",
        title: "Sponge",
        meaning: "Sponge plugins",
        requires: NEEDS_MINECRAFT,
        accepts: &["sponge"],
        version: Some(property("api", &Version(Sponge), DOES_NOTHING_YET)),
        build: None,
    },
    Velocity: PlatformFacts {
        type_name: "velocity",
        title: "Velocity",
        meaning: "Velocity plugins",
        requires: &[],
        accepts: &["velocity"],
        version: Some(property("version", &Version(Velocity), "Version for `use papermc velocity`")
            .with_default("Latest version")),
        build: Some(property("build", &Build(Velocity), "Build number for `use papermc velocity`")
            .with_default("Latest release build")),
    },
    BungeeCord: PlatformFacts {
        type_name: "bungeecord",
        title: "BungeeCord",
        meaning: "BungeeCord plugins",
        requires: &[],
        accepts: &["bungeecord"],
        version: Some(property("version", &Version(BungeeCord), DOES_NOTHING_YET)),
        build: Some(property("build", &Build(BungeeCord), DOES_NOTHING_YET)),
    },
    Fabric: PlatformFacts {
        type_name: "fabric",
        title: "Fabric Loader",
        meaning: "Fabric mods",
        requires: NEEDS_MINECRAFT,
        accepts: &["fabric"],
        version: Some(property("loader", &Version(Fabric), "Fabric loader version")
            .with_default("Latest version")),
        build: None,
    },
    Quilt: PlatformFacts {
        type_name: "quilt",
        title: "Quilt Loader",
        meaning: "Quilt and Fabric mods",
        requires: NEEDS_MINECRAFT,
        accepts: &["quilt", "fabric"],
        version: Some(property("loader", &Version(Quilt), "Quilt loader version")
            .with_default("Latest version")),
        build: None,
    },
    NeoForge: PlatformFacts {
        type_name: "neoforge",
        title: "NeoForge",
        meaning: "NeoForge mods",
        requires: NEEDS_MINECRAFT,
        accepts: &["neoforge"],
        version: Some(property("loader", &Version(NeoForge), "NeoForge version")
            .with_default("Latest version")),
        build: None,
    },
    Forge: PlatformFacts {
        type_name: "forge",
        title: "Forge",
        meaning: "Forge mods",
        requires: NEEDS_MINECRAFT,
        accepts: &["forge"],
        version: Some(property("loader", &Version(Forge), "Forge version")
            .with_default("Latest version")),
        build: None,
    },
}

impl PlatformKind {
    pub const fn type_name(self) -> &'static str {
        self.facts().type_name
    }

    pub const fn title(self) -> &'static str {
        self.facts().title
    }

    fn description(self) -> NodeDescription {
        let facts = self.facts();
        let properties = [&facts.version, &facts.build].into_iter().flatten();

        NodeDescription {
            name: facts.type_name,
            meaning: facts.meaning,
            entries: properties
                .map(|entry| DescribedEntry {
                    entry,
                    position: Position::Property,
                    required: false,
                    only_with: None,
                })
                .collect(),
            ..NodeDescription::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Platform {
    pub kind: PlatformKind,
    pub version: Option<String>,
    pub build: Option<String>,
}

impl Platform {
    pub const fn unpinned(kind: PlatformKind) -> Self {
        Self {
            kind,
            version: None,
            build: None,
        }
    }

    pub fn of_kind(platforms: &[Self], kind: PlatformKind) -> Option<&Self> {
        platforms.iter().find(|platform| platform.kind == kind)
    }

    pub fn minecraft_version(platforms: &[Self]) -> Option<&str> {
        Self::of_kind(platforms, PlatformKind::Minecraft)?
            .version
            .as_deref()
    }

    pub fn loaders(platforms: &[Self]) -> Vec<String> {
        let mut loaders: Vec<String> = Vec::new();

        for name in platforms.iter().flat_map(Self::accepts) {
            if !loaders.iter().any(|loader| loader == name) {
                loaders.push((*name).to_owned());
            }
        }

        loaders
    }

    pub fn type_name(&self) -> &'static str {
        self.kind.type_name()
    }

    pub fn follows_latest(&self) -> bool {
        let facts = self.kind.facts();
        let takes_one = [&facts.version, &facts.build]
            .into_iter()
            .flatten()
            .any(|entry| entry.meaning != DOES_NOTHING_YET);

        takes_one && self.version.is_none() && self.build.is_none()
    }

    pub fn needs_lookup(&self) -> bool {
        match self.kind {
            PlatformKind::Minecraft
            | PlatformKind::Fabric
            | PlatformKind::Quilt
            | PlatformKind::NeoForge
            | PlatformKind::Forge => exact_version(self.version.as_deref()).is_none(),
            PlatformKind::Bukkit
            | PlatformKind::Spigot
            | PlatformKind::Paper
            | PlatformKind::Purpur
            | PlatformKind::Folia
            | PlatformKind::Sponge
            | PlatformKind::Velocity
            | PlatformKind::BungeeCord => false,
        }
    }

    pub fn title(&self) -> &'static str {
        self.kind.title()
    }

    pub fn requires(&self) -> &'static [&'static str] {
        self.kind.facts().requires
    }

    pub fn accepts(&self) -> &'static [&'static str] {
        self.kind.facts().accepts
    }

    pub fn pinned_version(&self) -> Option<String> {
        let build = self.build.as_ref().map(|build| format!("build {build}"));

        match (&self.version, build) {
            (Some(version), Some(build)) => Some(format!("{version} {build}")),
            (Some(version), None) => Some(version.clone()),
            (None, build) => build,
        }
    }

    pub fn describe_variants() -> Vec<NodeDescription> {
        PlatformKind::ALL
            .iter()
            .map(|kind| kind.description())
            .collect()
    }
}

impl KdlNamedNode for Platform {
    const NODE_NAME: &'static str = "platform";
    const MEANING: &'static str = "Minecraft version, mod loader or server software";
}

impl KdlMaybeRead for Platform {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        reader.variants(Self::describe_variants);
        let type_name = reader.required_argument(&PLATFORM_TYPE);
        let mut kinds = PlatformKind::ALL.iter().copied();
        let Some(kind) = kinds.find(|kind| kind.type_name() == type_name) else {
            let type_names: Vec<&str> = PlatformKind::ALL
                .iter()
                .map(|kind| kind.type_name())
                .collect();
            reader.unknown_type(PLATFORM_TYPE.name, &type_name, &type_names);
            return None;
        };
        let facts = kind.facts();

        Some(Self {
            kind,
            version: facts
                .version
                .as_ref()
                .and_then(|entry| reader.property(entry)),
            build: facts
                .build
                .as_ref()
                .and_then(|entry| reader.property(entry)),
        })
    }
}

impl KdlWrite for Platform {
    fn write(&self, node: &mut KdlNode) {
        let facts = self.kind.facts();
        node.push(facts.type_name);

        for (property, value) in [(&facts.version, &self.version), (&facts.build, &self.build)] {
            if let (Some(property), Some(value)) = (property, value) {
                node.push((property.name, value.as_str()));
            }
        }
    }
}

impl std::fmt::Display for Platform {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write_entries(self, formatter)
    }
}
