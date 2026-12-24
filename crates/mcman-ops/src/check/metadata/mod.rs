use mcman_types::Side;

use crate::check::version::VersionRule;

mod fabric;
mod forge;
mod plugin;
mod quilt;

pub(crate) use forge::{JarManifest, UNKNOWN_VERSION};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataFile {
    FabricModJson,
    QuiltModJson,
    NeoForgeModsToml,
    ForgeModsToml,
    PaperPluginYml,
    PluginYml,
    VelocityPluginJson,
    BungeeYml,
}

impl MetadataFile {
    pub const ALL: [MetadataFile; 8] = [
        Self::FabricModJson,
        Self::QuiltModJson,
        Self::NeoForgeModsToml,
        Self::ForgeModsToml,
        Self::PaperPluginYml,
        Self::PluginYml,
        Self::VelocityPluginJson,
        Self::BungeeYml,
    ];

    pub fn path(self) -> &'static str {
        match self {
            Self::FabricModJson => "fabric.mod.json",
            Self::QuiltModJson => "quilt.mod.json",
            Self::NeoForgeModsToml => "META-INF/neoforge.mods.toml",
            Self::ForgeModsToml => "META-INF/mods.toml",
            Self::PaperPluginYml => "paper-plugin.yml",
            Self::PluginYml => "plugin.yml",
            Self::VelocityPluginJson => "velocity-plugin.json",
            Self::BungeeYml => "bungee.yml",
        }
    }

    pub fn made_for(self) -> &'static str {
        match self {
            Self::FabricModJson => "Fabric",
            Self::QuiltModJson => "Quilt",
            Self::NeoForgeModsToml => "NeoForge",
            Self::ForgeModsToml => "Forge",
            Self::PaperPluginYml => "Paper",
            Self::PluginYml => "Bukkit servers",
            Self::VelocityPluginJson => "Velocity",
            Self::BungeeYml => "BungeeCord",
        }
    }

    pub fn read(self, text: &str, jar: &JarManifest) -> Result<DeclaredMods, String> {
        let text = text.trim_start_matches('\u{feff}');

        match self {
            Self::FabricModJson => fabric::read(text),
            Self::QuiltModJson => quilt::read(text),
            Self::NeoForgeModsToml | Self::ForgeModsToml => forge::read(text, jar),
            Self::PaperPluginYml => plugin::read_paper(text),
            Self::PluginYml => plugin::read_bukkit(text),
            Self::VelocityPluginJson => plugin::read_velocity(text),
            Self::BungeeYml => plugin::read_bungee(text),
        }
    }
}

#[derive(Debug, Default)]
pub struct DeclaredMods {
    pub mods: Vec<ModMetadata>,
    pub nested_jars: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ModMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
    pub provides: Vec<ProvidedMod>,
    pub relations: Vec<Relation>,
    pub runs_on: Side,
    pub api_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvidedMod {
    pub id: String,
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationKind {
    Requires,
    WorksOnlyWith,
    Breaks,
    ConflictsWith,
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub kind: RelationKind,
    pub any_of: Vec<WantedMod>,
    pub side: Side,
    pub unless: Vec<String>,
    pub met_by_disabled_mods: bool,
}

#[derive(Clone, Debug)]
pub struct WantedMod {
    pub id: String,
    pub versions: VersionRule,
}

impl ModMetadata {
    pub fn named(id: String, version: String) -> Self {
        Self {
            name: id.clone(),
            id,
            version,
            provides: Vec::new(),
            relations: Vec::new(),
            runs_on: Side::Both,
            api_version: None,
        }
    }
}

impl Relation {
    pub fn on(kind: RelationKind, id: impl Into<String>, versions: VersionRule) -> Self {
        Self {
            kind,
            any_of: vec![WantedMod {
                id: id.into(),
                versions,
            }],
            side: Side::Both,
            unless: Vec::new(),
            met_by_disabled_mods: false,
        }
    }
}
