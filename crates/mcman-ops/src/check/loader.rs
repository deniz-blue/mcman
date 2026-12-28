use mcman_jar::{MetadataFile, Nesting};
use mcman_model::platform::{Platform, PlatformKind};
use mvn_version::ComparableVersion;

const FIRST_GAME_WITH_NEOFORGE_TOML: &str = "1.20.5";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JarLoader {
    Fabric,
    Quilt,
    NeoForge,
    Forge,
    Bukkit,
    Paper,
    Velocity,
    BungeeCord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondCopy {
    OlderIgnored,
    OneIgnored,
    Refused,
}

impl JarLoader {
    pub fn of_platform(platform: &Platform) -> Option<Self> {
        match platform.kind {
            PlatformKind::Fabric => Some(Self::Fabric),
            PlatformKind::Quilt => Some(Self::Quilt),
            PlatformKind::NeoForge => Some(Self::NeoForge),
            PlatformKind::Forge => Some(Self::Forge),
            PlatformKind::Bukkit | PlatformKind::Spigot => Some(Self::Bukkit),
            PlatformKind::Paper | PlatformKind::Purpur | PlatformKind::Folia => Some(Self::Paper),
            PlatformKind::Velocity => Some(Self::Velocity),
            PlatformKind::BungeeCord => Some(Self::BungeeCord),
            PlatformKind::Minecraft | PlatformKind::Sponge => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
            Self::Bukkit => "the server",
            Self::Paper => "Paper",
            Self::Velocity => "Velocity",
            Self::BungeeCord => "BungeeCord",
        }
    }

    pub fn runs_mods(self) -> bool {
        matches!(
            self,
            Self::Fabric | Self::Quilt | Self::NeoForge | Self::Forge
        )
    }

    pub fn folder(self) -> &'static str {
        if self.runs_mods() {
            "mods"
        } else {
            "plugins"
        }
    }

    pub fn metadata_files(self, game: Option<&str>) -> &'static [MetadataFile] {
        use MetadataFile::{
            BungeeYml, FabricModJson, ForgeModsToml, NeoForgeModsToml, PaperPluginYml, PluginYml,
            QuiltModJson, VelocityPluginJson,
        };

        let before_neoforge_toml = game.is_some_and(|game| {
            ComparableVersion::new(game) < ComparableVersion::new(FIRST_GAME_WITH_NEOFORGE_TOML)
        });

        match self {
            Self::Fabric => &[FabricModJson],
            Self::Quilt => &[QuiltModJson, FabricModJson],
            Self::NeoForge if before_neoforge_toml => &[ForgeModsToml],
            Self::NeoForge => &[NeoForgeModsToml],
            Self::Forge => &[ForgeModsToml],
            Self::Bukkit => &[PluginYml],
            Self::Paper => &[PaperPluginYml, PluginYml],
            Self::Velocity => &[VelocityPluginJson],
            Self::BungeeCord => &[BungeeYml, PluginYml],
        }
    }

    pub fn loads_nested(self, nesting: Nesting, read_from: Option<MetadataFile>) -> bool {
        match nesting {
            Nesting::JarJar => matches!(self, Self::NeoForge | Self::Forge),
            Nesting::Quilt => read_from == Some(MetadataFile::QuiltModJson),
            Nesting::Fabric => read_from == Some(MetadataFile::FabricModJson),
        }
    }

    pub fn second_copy(self) -> SecondCopy {
        match self {
            Self::Fabric | Self::NeoForge | Self::Forge => SecondCopy::OlderIgnored,
            Self::BungeeCord => SecondCopy::OneIgnored,
            Self::Quilt | Self::Bukkit | Self::Paper | Self::Velocity => SecondCopy::Refused,
        }
    }

    pub fn comes_with(self, id: &str) -> bool {
        let ids: &[&str] = match self {
            Self::Fabric => &["minecraft", "java", "fabricloader", "mixinextras"],
            Self::Quilt => &[
                "minecraft",
                "java",
                "quilt_loader",
                "fabricloader",
                "mixinextras",
            ],
            Self::NeoForge | Self::Forge => &[
                "minecraft",
                "java",
                "neoforge",
                "forge",
                "fml",
                "mixinextras",
            ],
            Self::Velocity => &["velocity"],
            Self::Bukkit | Self::Paper | Self::BungeeCord => &[],
        };

        ids.contains(&id)
    }

    pub fn own_id(self) -> Option<&'static str> {
        match self {
            Self::Fabric => Some("fabricloader"),
            Self::Quilt => Some("quilt_loader"),
            Self::NeoForge => Some("neoforge"),
            Self::Forge => Some("forge"),
            Self::Bukkit | Self::Paper | Self::Velocity | Self::BungeeCord => None,
        }
    }

    pub fn also_accepted_versions(self, game: &str) -> Option<(&'static str, &'static str)> {
        match (self, game) {
            (Self::NeoForge, "1.21.1") => Some(("1.21", "21.0.166")),
            (Self::Forge, "1.19.2") => Some(("1.19.1", "42.0.9")),
            _ => None,
        }
    }
}
