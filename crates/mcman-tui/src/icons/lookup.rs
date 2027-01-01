use mcman_model::{manifest::TargetType, platform::PlatformKind};

use crate::icons::Icon;

impl Icon {
    pub fn of_platform(kind: PlatformKind) -> Icon {
        match kind {
            PlatformKind::Minecraft => Self::MinecraftPlatform,
            PlatformKind::Bukkit => Self::BukkitPlatform,
            PlatformKind::Spigot => Self::SpigotPlatform,
            PlatformKind::Paper => Self::PaperPlatform,
            PlatformKind::Purpur => Self::PurpurPlatform,
            PlatformKind::Folia => Self::FoliaPlatform,
            PlatformKind::Sponge => Self::SpongePlatform,
            PlatformKind::Velocity => Self::VelocityPlatform,
            PlatformKind::BungeeCord => Self::BungeeCordPlatform,
            PlatformKind::Fabric => Self::FabricPlatform,
            PlatformKind::Quilt => Self::QuiltPlatform,
            PlatformKind::NeoForge => Self::NeoForgePlatform,
            PlatformKind::Forge => Self::ForgePlatform,
        }
    }

    pub fn of_platform_named(name: &str) -> Option<Icon> {
        PlatformKind::ALL
            .iter()
            .find(|kind| kind.type_name() == name)
            .map(|kind| Self::of_platform(*kind))
    }

    pub fn of_target(kind: TargetType) -> Icon {
        match kind {
            TargetType::Files => Self::FolderClosed,
            TargetType::Client => Self::Client,
            TargetType::Server => Self::Server,
            TargetType::Packwiz { .. } => Self::Packwiz,
            TargetType::Mrpack => Self::Mrpack,
            TargetType::CurseForge => Self::CurseForge,
            TargetType::Packweave => Self::Packweave,
            TargetType::Unsup => Self::Unsup,
        }
    }

    pub fn of_format_named(name: &str) -> Option<Icon> {
        name.parse().ok().map(Self::of_target)
    }

    pub fn of_file(name: &str) -> Icon {
        let extension = name.rsplit_once('.').map(|(_, extension)| extension);

        match extension.unwrap_or_default().to_ascii_lowercase().as_str() {
            "jar" => Self::Jar,
            "properties" | "cfg" | "conf" | "ini" => Self::Config,
            "toml" => Self::TomlFile,
            "json" | "json5" | "mcmeta" => Self::JsonFile,
            "yml" | "yaml" => Self::YamlFile,
            "txt" | "snbt" => Self::TextFile,
            "png" | "jpg" | "jpeg" | "gif" | "webp" => Self::Image,
            "sh" | "zs" => Self::Script,
            "js" => Self::JavascriptFile,
            "lua" => Self::LuaFile,
            "py" | "groovy" | "mcfunction" => Self::CodeFile,
            "zip" | "mrpack" => Self::Archive,
            "gz" | "tar" | "7z" => Self::TarGzOr7z,
            "md" => Self::MarkdownFile,
            "log" => Self::LogFile,
            "bat" => Self::BatchFile,
            _ => Self::PlainFile,
        }
    }
}
