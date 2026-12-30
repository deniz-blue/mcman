use mcman_kdl::AllowedValue;
use mcman_types::Side;

use crate::addons::AddonKind;
use crate::platform::PlatformKind;
use crate::satisfies::LATEST;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelValue {
    AddonProject(AddonKind),
    AddonVersion(AddonKind),
    AddonBuild(AddonKind),
    AddonFile(AddonKind),
    PlatformVersion(PlatformKind),
    PlatformBuild(PlatformKind),
    FabricInstallerVersion,
    ModLoader,
    InstallFolder,
}

impl ModelValue {
    pub fn suggestions(self) -> &'static [AllowedValue] {
        match self {
            Self::ModLoader => MOD_LOADERS,
            Self::InstallFolder => INSTALL_FOLDERS,
            Self::AddonProject(AddonKind::PaperMc) => PAPERMC_PROJECTS,
            Self::AddonVersion(AddonKind::Modrinth | AddonKind::CurseForge) => LATEST_VERSION,
            _ => &[],
        }
    }
}

pub(crate) const SIDES: &[AllowedValue] = &[
    AllowedValue::new(Side::Client.name(), "only on clients"),
    AllowedValue::new(Side::Server.name(), "only on the server"),
    AllowedValue::new(Side::Both.name(), "on clients and the server"),
];

const MOD_LOADERS: &[AllowedValue] = &[
    AllowedValue::new("fabric", "a Fabric mod"),
    AllowedValue::new("quilt", "a Quilt mod"),
    AllowedValue::new("neoforge", "a NeoForge mod"),
    AllowedValue::new("forge", "a Forge mod"),
    AllowedValue::new("paper", "a Paper plugin"),
    AllowedValue::new("purpur", "a Purpur plugin"),
    AllowedValue::new("folia", "a Folia plugin"),
    AllowedValue::new("spigot", "a Spigot plugin"),
    AllowedValue::new("bukkit", "a Bukkit plugin"),
    AllowedValue::new("sponge", "a Sponge plugin"),
    AllowedValue::new("velocity", "a Velocity plugin"),
    AllowedValue::new("bungeecord", "a BungeeCord plugin"),
    AllowedValue::new("datapack", "a data pack"),
    AllowedValue::new("minecraft", "a resource pack"),
    AllowedValue::new("iris", "a shader for Iris"),
    AllowedValue::new("optifine", "a shader for OptiFine"),
];

const INSTALL_FOLDERS: &[AllowedValue] = &[
    AllowedValue::new("mods", "mod jars"),
    AllowedValue::new("plugins", "server plugins"),
    AllowedValue::new("config", "settings files"),
    AllowedValue::new("resourcepacks", "resource packs"),
    AllowedValue::new("shaderpacks", "shader packs"),
    AllowedValue::new("datapacks", "data packs"),
];

const LATEST_VERSION: &[AllowedValue] = &[AllowedValue::new(LATEST, "latest release")];

const PAPERMC_PROJECTS: &[AllowedValue] = &[
    AllowedValue::new("paper", "the Paper server"),
    AllowedValue::new("folia", "the Folia server"),
    AllowedValue::new("velocity", "the Velocity proxy"),
    AllowedValue::new("waterfall", "the Waterfall proxy"),
];
