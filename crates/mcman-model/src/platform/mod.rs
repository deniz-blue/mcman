use mcman_kdl::{kdl_variants, EntryDescription, KdlNamedNode, ValueKind};

const PLATFORM_TYPE: EntryDescription = EntryDescription::new(
    "platform",
    ValueKind::Variant,
    "which game, loader or server software",
);

pub mod bukkit;
pub mod bungeecord;
pub mod fabric;
pub mod folia;
pub mod forge;
pub mod minecraft;
pub mod neoforge;
pub mod paper;
pub mod purpur;
pub mod quilt;
pub mod spigot;
pub mod sponge;
pub mod velocity;

pub const DOES_NOTHING_YET: &str = "Not used yet";

pub trait PlatformDependencies {
    const REQUIRES: &'static [&'static str];
    const ACCEPTS: &'static [&'static str];
}

kdl_variants! {
    Platform(PlatformKind) reads PLATFORM_TYPE {
        Minecraft => minecraft::MinecraftPlatform,
        Bukkit => bukkit::BukkitPlatform,
        Spigot => spigot::SpigotPlatform,
        Paper => paper::PaperPlatform,
        Purpur => purpur::PurpurPlatform,
        Folia => folia::FoliaPlatform,
        Sponge => sponge::SpongePlatform,
        Velocity => velocity::VelocityPlatform,
        BungeeCord => bungeecord::BungeeCordPlatform,
        Fabric => fabric::FabricPlatform,
        Quilt => quilt::QuiltPlatform,
        NeoForge => neoforge::NeoForgePlatform,
        Forge => forge::ForgePlatform,
    }
}

impl KdlNamedNode for Platform {
    const NODE_NAME: &'static str = "platform";
    const MEANING: &'static str = "Minecraft version, mod loader or server software";
}

macro_rules! platform_constant {
    ($platform:ident, $constant:ident) => {
        match $platform {
            Self::Minecraft(_) => minecraft::MinecraftPlatform::$constant,
            Self::Bukkit(_) => bukkit::BukkitPlatform::$constant,
            Self::Spigot(_) => spigot::SpigotPlatform::$constant,
            Self::Paper(_) => paper::PaperPlatform::$constant,
            Self::Purpur(_) => purpur::PurpurPlatform::$constant,
            Self::Folia(_) => folia::FoliaPlatform::$constant,
            Self::Sponge(_) => sponge::SpongePlatform::$constant,
            Self::Velocity(_) => velocity::VelocityPlatform::$constant,
            Self::BungeeCord(_) => bungeecord::BungeeCordPlatform::$constant,
            Self::Fabric(_) => fabric::FabricPlatform::$constant,
            Self::Quilt(_) => quilt::QuiltPlatform::$constant,
            Self::NeoForge(_) => neoforge::NeoForgePlatform::$constant,
            Self::Forge(_) => forge::ForgePlatform::$constant,
        }
    };
}

impl Platform {
    pub fn requires(&self) -> &'static [&'static str] {
        platform_constant!(self, REQUIRES)
    }

    pub fn accepts(&self) -> &'static [&'static str] {
        platform_constant!(self, ACCEPTS)
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Minecraft(_) => "Minecraft",
            Self::Bukkit(_) => "Bukkit",
            Self::Spigot(_) => "Spigot",
            Self::Paper(_) => "Paper",
            Self::Purpur(_) => "Purpur",
            Self::Folia(_) => "Folia",
            Self::Sponge(_) => "Sponge",
            Self::Velocity(_) => "Velocity",
            Self::BungeeCord(_) => "BungeeCord",
            Self::Fabric(_) => "Fabric Loader",
            Self::Quilt(_) => "Quilt Loader",
            Self::NeoForge(_) => "NeoForge",
            Self::Forge(_) => "Forge",
        }
    }

    pub fn pinned_version(&self) -> Option<String> {
        let (version, build) = match self {
            Self::Minecraft(platform) => (platform.version.as_ref(), None),
            Self::Bukkit(platform) => (None, platform.build.as_ref()),
            Self::Spigot(platform) => (None, platform.build.as_ref()),
            Self::Paper(platform) => (None, platform.build.as_ref()),
            Self::Purpur(platform) => (None, platform.build.as_ref()),
            Self::Folia(platform) => (None, platform.build.as_ref()),
            Self::Sponge(platform) => (platform.api.as_ref(), None),
            Self::Velocity(platform) => (platform.version.as_ref(), platform.build.as_ref()),
            Self::BungeeCord(platform) => (platform.version.as_ref(), platform.build.as_ref()),
            Self::Fabric(platform) => (platform.loader.as_ref(), None),
            Self::Quilt(platform) => (platform.loader.as_ref(), None),
            Self::NeoForge(platform) => (platform.loader.as_ref(), None),
            Self::Forge(platform) => (platform.loader.as_ref(), None),
        };
        let build = build.map(|build| format!("build {build}"));

        match (version, build) {
            (Some(version), Some(build)) => Some(format!("{version} {build}")),
            (Some(version), None) => Some(version.clone()),
            (None, build) => build,
        }
    }
}
