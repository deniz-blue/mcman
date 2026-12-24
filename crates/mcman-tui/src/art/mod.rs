use crate::{
    colors::{Rgb, ADDON, FILES, GROUP, INCLUDE, TARGET},
    icons::Icon,
};

mod raster;
mod stamp;

pub(crate) use stamp::{overlay, stamp, stamp_within, IconArt};

const RED: Rgb = (239, 83, 80);
const GREEN: Rgb = (102, 187, 106);
const BLUE: Rgb = (66, 165, 245);
const YELLOW: Rgb = (255, 202, 40);
const PURPLE: Rgb = (186, 104, 200);
const PINK: Rgb = (240, 98, 146);

const MINECRAFT_BLOCK: Rgb = (76, 175, 80);

// Each logo's own hue at one lightness (OKLCH 0.76, chroma at most 0.15). The red ones are
// muted further, so that only errors are red.
const MODRINTH: Rgb = (82, 205, 134);
const CURSEFORGE: Rgb = (255, 141, 106);
const GITHUB: Rgb = (172, 178, 183);
const HANGAR: Rgb = (131, 178, 254);
const MAVEN: Rgb = (218, 160, 158);
const JENKINS: Rgb = (218, 161, 151);
const UNSUP: Rgb = (93, 204, 127);
const FABRIC: Rgb = (200, 172, 135);
const QUILT: Rgb = (200, 151, 250);
const NEOFORGE: Rgb = (244, 150, 101);
const FORGE: Rgb = (160, 169, 251);
const PAPER: Rgb = (172, 178, 183);
const PURPUR: Rgb = (185, 162, 238);
const SPIGOT: Rgb = (208, 171, 100);
const BUKKIT: Rgb = (229, 159, 108);
const FOLIA: Rgb = (137, 197, 107);
const VELOCITY: Rgb = (108, 190, 216);
const BUNGEECORD: Rgb = (195, 177, 113);
const SPONGE: Rgb = (198, 178, 75);

#[derive(Clone, Copy)]
enum Ink {
    OwnColours,
    OfTheText,
    Of(Rgb),
}

macro_rules! drawings {
    ($($drawing:ident: $file:literal $ink:expr,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Drawing {
            $($drawing,)*
        }

        impl Drawing {
            fn svg(self) -> &'static str {
                match self {
                    $(Self::$drawing => include_str!(concat!("../../art/", $file, ".svg")),)*
                }
            }

            fn ink(self) -> Ink {
                match self {
                    $(Self::$drawing => $ink,)*
                }
            }
        }
    };
}

drawings! {
    Folder: "material-icon-theme/folder" Ink::Of(FILES),
    FolderOpen: "material-icon-theme/folder-open" Ink::Of(FILES),
    Minecraft: "material-icon-theme/minecraft" Ink::OwnColours,
    Clipboard: "material-design-icons/clipboard-list-outline" Ink::OfTheText,
    SettingsFile: "material-icon-theme/settings" Ink::Of(FILES),
    Toml: "material-icon-theme/toml" Ink::Of(FILES),
    Json: "material-icon-theme/json" Ink::Of(FILES),
    Yaml: "material-icon-theme/yaml" Ink::Of(FILES),
    Document: "material-icon-theme/document" Ink::Of(FILES),
    Readme: "material-icon-theme/readme" Ink::Of(FILES),
    ImageFile: "material-icon-theme/image" Ink::Of(FILES),
    Console: "material-icon-theme/console" Ink::Of(FILES),
    Zip: "material-icon-theme/zip" Ink::Of(FILES),
    Jar: "material-icon-theme/jar" Ink::Of(FILES),
    Javascript: "material-icon-theme/javascript" Ink::Of(FILES),
    Lua: "material-icon-theme/lua" Ink::Of(FILES),
    Log: "material-icon-theme/log" Ink::Of(FILES),
    Braces: "material-design-icons/code-braces" Ink::Of(GROUP),
    Import: "material-design-icons/import" Ink::Of(INCLUDE),
    Export: "material-design-icons/export" Ink::Of(TARGET),
    Box: "material-design-icons/package-variant-closed" Ink::Of(ADDON),
    Modrinth: "simple-icons/modrinth" Ink::Of(MODRINTH),
    CurseForge: "simple-icons/curseforge" Ink::Of(CURSEFORGE),
    GitHub: "simple-icons/github" Ink::Of(GITHUB),
    Maven: "simple-icons/apachemaven" Ink::Of(MAVEN),
    Jenkins: "simple-icons/jenkins" Ink::Of(JENKINS),
    Hangar: "hangar/hangar" Ink::Of(HANGAR),
    Unsup: "unsup/unsup" Ink::Of(UNSUP),
    Prism: "prism/prism" Ink::OwnColours,
    Link: "material-design-icons/link-variant" Ink::Of(FILES),
    Fabric: "modrinth-loaders/fabric" Ink::Of(FABRIC),
    Quilt: "modrinth-loaders/quilt" Ink::Of(QUILT),
    NeoForge: "modrinth-loaders/neoforge" Ink::Of(NEOFORGE),
    Forge: "modrinth-loaders/forge" Ink::Of(FORGE),
    Paper: "modrinth-loaders/paper" Ink::Of(PAPER),
    Purpur: "modrinth-loaders/purpur" Ink::Of(PURPUR),
    Spigot: "modrinth-loaders/spigot" Ink::Of(SPIGOT),
    Bukkit: "modrinth-loaders/bukkit" Ink::Of(BUKKIT),
    Folia: "modrinth-loaders/folia" Ink::Of(FOLIA),
    Velocity: "modrinth-loaders/velocity" Ink::Of(VELOCITY),
    BungeeCord: "modrinth-loaders/bungeecord" Ink::Of(BUNGEECORD),
    Sponge: "modrinth-loaders/sponge" Ink::Of(SPONGE),
    Overwrite: "material-design-icons/autorenew" Ink::Of(FILES),
    Keep: "material-design-icons/lock" Ink::Of(YELLOW),
    Newer: "material-design-icons/arrow-up-bold-circle" Ink::Of(BLUE),
    Pinned: "material-design-icons/pin" Ink::Of(YELLOW),
    Unpinned: "material-design-icons/balloon" Ink::Of(PURPLE),
    Unsaved: "material-design-icons/content-save" Ink::Of(BLUE),
    Error: "material-design-icons/close-circle" Ink::Of(RED),
    Done: "material-design-icons/check-circle" Ink::Of(GREEN),
    Downloads: "material-design-icons/download" Ink::Of(FILES),
    Follows: "material-design-icons/heart" Ink::Of(PINK),
    Add: "material-design-icons/plus" Ink::Of(GREEN),
    Settings: "material-design-icons/cog" Ink::Of(FILES),
    Quit: "material-design-icons/exit-to-app" Ink::Of(FILES),
    Details: "material-design-icons/magnify" Ink::Of(FILES),
    Undo: "material-design-icons/undo" Ink::Of(FILES),
    Busy: "material-design-icons/timer-sand" Ink::Of(YELLOW),
    Held: "material-design-icons/hand-back-right" Ink::Of(YELLOW),
}

pub(crate) fn tint_of(icon: Icon) -> Option<Rgb> {
    let drawing = Drawing::of_icon(icon)?;
    let marks_a_node = !matches!(
        drawing,
        Drawing::Overwrite
            | Drawing::Keep
            | Drawing::Newer
            | Drawing::Pinned
            | Drawing::Unpinned
            | Drawing::Unsaved
            | Drawing::Error
            | Drawing::Done
            | Drawing::Downloads
            | Drawing::Follows
            | Drawing::Add
            | Drawing::Settings
            | Drawing::Quit
            | Drawing::Details
            | Drawing::Undo
            | Drawing::Busy
            | Drawing::Held
    );

    match drawing.ink() {
        _ if !marks_a_node => None,
        Ink::Of(ink) => Some(ink),
        Ink::OfTheText => None,
        Ink::OwnColours => (drawing == Drawing::Minecraft).then_some(MINECRAFT_BLOCK),
    }
}

impl Drawing {
    pub(crate) fn of_icon(icon: Icon) -> Option<Drawing> {
        Some(match icon {
            Icon::FolderOpen => Self::FolderOpen,
            Icon::FolderClosed => Self::Folder,
            Icon::Group => Self::Braces,
            Icon::Include => Self::Import,
            Icon::Target => Self::Export,
            Icon::Pack => Self::Clipboard,
            Icon::MinecraftPlatform => Self::Minecraft,
            Icon::Fabric | Icon::FabricPlatform => Self::Fabric,
            Icon::QuiltPlatform => Self::Quilt,
            Icon::NeoForgePlatform => Self::NeoForge,
            Icon::ForgePlatform => Self::Forge,
            Icon::PaperMc | Icon::PaperPlatform => Self::Paper,
            Icon::PurpurPlatform => Self::Purpur,
            Icon::Spigot | Icon::SpigotPlatform => Self::Spigot,
            Icon::BukkitPlatform => Self::Bukkit,
            Icon::FoliaPlatform => Self::Folia,
            Icon::VelocityPlatform => Self::Velocity,
            Icon::BungeeCordPlatform => Self::BungeeCord,
            Icon::SpongePlatform => Self::Sponge,
            Icon::Config => Self::SettingsFile,
            Icon::PlainFile => Self::Document,
            Icon::Image => Self::ImageFile,
            Icon::Script => Self::Console,
            Icon::Archive => Self::Zip,
            Icon::Jar => Self::Jar,
            Icon::Box => Self::Box,
            Icon::Modrinth => Self::Modrinth,
            Icon::CurseForge => Self::CurseForge,
            Icon::GitHub => Self::GitHub,
            Icon::Maven => Self::Maven,
            Icon::Jenkins => Self::Jenkins,
            Icon::Hangar => Self::Hangar,
            Icon::Unsup => Self::Unsup,
            Icon::PrismLauncher => Self::Prism,
            Icon::Url => Self::Link,
            Icon::Overwrite => Self::Overwrite,
            Icon::Keep => Self::Keep,
            Icon::Newer | Icon::Update => Self::Newer,
            Icon::Pinned => Self::Pinned,
            Icon::Unpinned => Self::Unpinned,
            Icon::Unsaved | Icon::Save => Self::Unsaved,
            Icon::Error => Self::Error,
            Icon::Done | Icon::Marked | Icon::Chosen => Self::Done,
            Icon::Downloads => Self::Downloads,
            Icon::Follows => Self::Follows,
            Icon::Add => Self::Add,
            Icon::Settings => Self::Settings,
            Icon::Quit => Self::Quit,
            Icon::Details => Self::Details,
            Icon::Undo => Self::Undo,
            Icon::Busy => Self::Busy,
            Icon::Held => Self::Held,
            _ => return None,
        })
    }

    pub(crate) fn of_file(name: &str) -> Drawing {
        let extension = name.rsplit('.').next().unwrap_or_default();

        match extension.to_ascii_lowercase().as_str() {
            "toml" => Self::Toml,
            "json" | "json5" | "mcmeta" => Self::Json,
            "yml" | "yaml" => Self::Yaml,
            "properties" | "cfg" | "conf" | "ini" => Self::SettingsFile,
            "png" | "jpg" | "jpeg" | "gif" | "webp" => Self::ImageFile,
            "md" => Self::Readme,
            "jar" => Self::Jar,
            "zip" | "mrpack" => Self::Zip,
            "js" => Self::Javascript,
            "lua" => Self::Lua,
            "sh" | "bat" | "zs" => Self::Console,
            "log" => Self::Log,
            _ => Self::Document,
        }
    }
}
