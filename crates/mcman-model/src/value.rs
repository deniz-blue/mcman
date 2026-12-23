use mcman_kdl::Choice;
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
    pub fn suggestions(self) -> &'static [Choice] {
        match self {
            Self::ModLoader => MOD_LOADERS,
            Self::InstallFolder => INSTALL_FOLDERS,
            Self::AddonProject(AddonKind::PaperMc) => PAPERMC_PROJECTS,
            Self::AddonVersion(AddonKind::Modrinth | AddonKind::CurseForge) => CHANNELS,
            _ => &[],
        }
    }
}

pub(crate) const SIDES: &[Choice] = &{
    let mut choices = [Choice::new("", ""); Side::ALL.len()];
    let mut index = 0;

    while index < choices.len() {
        let side = Side::ALL[index];
        choices[index] = Choice::new(side.name(), side_meaning(side));
        index += 1;
    }

    choices
};

const fn side_meaning(side: Side) -> &'static str {
    match side {
        Side::Client => "only on clients",
        Side::Server => "only on the server",
        Side::Both => "on clients and the server",
    }
}

const MOD_LOADERS: &[Choice] = &[
    Choice::new("fabric", "a Fabric mod"),
    Choice::new("quilt", "a Quilt mod"),
    Choice::new("neoforge", "a NeoForge mod"),
    Choice::new("forge", "a Forge mod"),
    Choice::new("paper", "a Paper plugin"),
    Choice::new("purpur", "a Purpur plugin"),
    Choice::new("folia", "a Folia plugin"),
    Choice::new("spigot", "a Spigot plugin"),
    Choice::new("bukkit", "a Bukkit plugin"),
    Choice::new("sponge", "a Sponge plugin"),
    Choice::new("velocity", "a Velocity plugin"),
    Choice::new("bungeecord", "a BungeeCord plugin"),
    Choice::new("datapack", "a data pack"),
    Choice::new("minecraft", "a resource pack"),
    Choice::new("iris", "a shader for Iris"),
    Choice::new("optifine", "a shader for OptiFine"),
];

const INSTALL_FOLDERS: &[Choice] = &[
    Choice::new("mods", "mod jars"),
    Choice::new("plugins", "server plugins"),
    Choice::new("config", "settings files"),
    Choice::new("resourcepacks", "resource packs"),
    Choice::new("shaderpacks", "shader packs"),
    Choice::new("datapacks", "data packs"),
];

const CHANNELS: &[Choice] = &[
    Choice::new(LATEST, "follow the newest release"),
    Choice::new("beta", "follow the newest beta or release"),
    Choice::new("alpha", "follow the newest of anything"),
];

const PAPERMC_PROJECTS: &[Choice] = &[
    Choice::new("paper", "the Paper server"),
    Choice::new("folia", "the Folia server"),
    Choice::new("velocity", "the Velocity proxy"),
    Choice::new("waterfall", "the Waterfall proxy"),
];
