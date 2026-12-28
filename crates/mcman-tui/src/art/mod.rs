use crate::{
    colors::{Rgb, ADDON, FILES, GROUP, INCLUDE, PLATFORM, TARGET},
    icons::{Icon, IconSet},
};

mod raster;
mod stamp;

pub(crate) use stamp::{overlay, stamp, stamp_within, IconArt};

const RED: Rgb = (239, 83, 80);
const GREEN: Rgb = (102, 187, 106);
const BLUE: Rgb = (66, 165, 245);
const YELLOW: Rgb = (255, 202, 40);
const PINK: Rgb = (240, 98, 146);

const CURSEFORGE_BRAND: Rgb = (241, 100, 54);

// Each logo's own hue at one lightness (OKLCH 0.76, chroma at most 0.15). The red ones are
// muted further, so that only errors are red.
const MODRINTH: Rgb = (82, 205, 134);
const CURSEFORGE: Rgb = (255, 141, 106);
const GIT: Rgb = (233, 153, 136);
const MINECRAFT: Rgb = (76, 175, 80);
const GITHUB: Rgb = (172, 178, 183);
const HANGAR: Rgb = (131, 178, 254);
const MAVEN: Rgb = (218, 160, 158);
const JENKINS: Rgb = (218, 161, 151);
const UNSUP: Rgb = (93, 204, 127);
const CLIENT: Rgb = (127, 182, 240);
const SERVER: Rgb = (127, 208, 176);
const PACKWIZ: Rgb = (183, 154, 240);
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
    ($($drawing:ident: $file:literal $ink:expr $(, stroke $stroke_file:literal $stroke_ink:expr)?;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Drawing {
            $($drawing,)*
        }

        impl Drawing {
            fn art(self, set: IconSet) -> (&'static [u8], Ink) {
                match self {
                    $(Self::$drawing => {
                        $(if set == IconSet::Stroke {
                            return (include_bytes!(concat!("../../art/", $stroke_file)), $stroke_ink);
                        })?

                        (include_bytes!(concat!("../../art/", $file)), $ink)
                    })*
                }
            }
        }
    };
}

drawings! {
    Folder: "material-icon-theme/folder.svg" Ink::Of(FILES);
    FolderOpen: "material-icon-theme/folder-open.svg" Ink::Of(FILES);
    Clipboard: "material-design-icons/clipboard-list-outline.svg" Ink::OfTheText;
    SettingsFile: "material-icon-theme/settings.svg" Ink::Of(FILES);
    Toml: "material-icon-theme/toml.svg" Ink::Of(FILES);
    Json: "material-icon-theme/json.svg" Ink::Of(FILES);
    Yaml: "material-icon-theme/yaml.svg" Ink::Of(FILES);
    Document: "material-icon-theme/document.svg" Ink::Of(FILES);
    Readme: "material-icon-theme/readme.svg" Ink::Of(FILES);
    ImageFile: "material-icon-theme/image.svg" Ink::Of(FILES);
    Console: "material-icon-theme/console.svg" Ink::Of(FILES);
    Zip: "material-icon-theme/zip.svg" Ink::Of(FILES);
    Jar: "material-icon-theme/jar.svg" Ink::Of(FILES);
    Javascript: "material-icon-theme/javascript.svg" Ink::Of(FILES);
    Lua: "material-icon-theme/lua.svg" Ink::Of(FILES);
    Log: "material-icon-theme/log.svg" Ink::Of(FILES);
    Braces: "material-design-icons/code-braces.svg" Ink::Of(GROUP);
    Import: "material-design-icons/import.svg" Ink::Of(INCLUDE);
    Export: "material-design-icons/export.svg" Ink::Of(TARGET);
    Layers: "material-design-icons/layers-triple-outline.svg" Ink::Of(PLATFORM);
    Box: "material-design-icons/package-variant-closed.svg" Ink::Of(ADDON);
    Minecraft: "selfhst/minecraft.svg" Ink::OwnColours, stroke "tabler/brand-minecraft.svg" Ink::Of(MINECRAFT);
    Modrinth: "selfhst/modrinth.svg" Ink::OwnColours, stroke "simple-icons/modrinth.svg" Ink::Of(MODRINTH);
    CurseForge: "simple-icons/curseforge.svg" Ink::Of(CURSEFORGE_BRAND), stroke "outline/curseforge.svg" Ink::Of(CURSEFORGE);
    GitHub: "simple-icons/github.svg" Ink::OfTheText, stroke "tabler/brand-github.svg" Ink::Of(GITHUB);
    Git: "svg-logos/git.svg" Ink::OwnColours, stroke "tabler/brand-git.svg" Ink::Of(GIT);
    Download: "material-design-icons/download.svg" Ink::Of(FILES), stroke "tabler/download.svg" Ink::Of(FILES);
    Maven: "devicon/maven.png" Ink::OwnColours, stroke "outline/maven.svg" Ink::Of(MAVEN);
    Jenkins: "selfhst/jenkins.png" Ink::OwnColours, stroke "lucide-lab/tie-bow.svg" Ink::Of(JENKINS);
    Hangar: "hangar/hangar.png" Ink::OwnColours, stroke "outline/hangar.svg" Ink::Of(HANGAR);
    Unsup: "unsup/unsup.svg" Ink::OwnColours, stroke "outline/unsup.svg" Ink::Of(UNSUP);
    Client: "tabler/device-desktop.svg" Ink::Of(CLIENT);
    Server: "tabler/server.svg" Ink::Of(SERVER);
    Packwiz: "packwiz/packwiz.png" Ink::OwnColours, stroke "outline/packwiz.svg" Ink::Of(PACKWIZ);
    Packweave: "packweave/packweave.png" Ink::OwnColours, stroke "outline/packweave.svg" Ink::OfTheText;
    Mrpack: "mrpack/mrpack.png" Ink::OwnColours, stroke "outline/mrpack.svg" Ink::Of(MODRINTH);
    Prism: "prism/prism.svg" Ink::OwnColours, stroke "outline/prism.svg" Ink::OfTheText;
    Fabric: "fabric/fabric.png" Ink::OwnColours, stroke "modrinth-loaders/fabric.svg" Ink::Of(FABRIC);
    Quilt: "quilt/quilt.svg" Ink::OwnColours, stroke "modrinth-loaders/quilt.svg" Ink::Of(QUILT);
    NeoForge: "neoforge/neoforge.png" Ink::OwnColours, stroke "modrinth-loaders/neoforge.svg" Ink::Of(NEOFORGE);
    Forge: "forge/forge.jpg" Ink::OwnColours, stroke "modrinth-loaders/forge.svg" Ink::Of(FORGE);
    Paper: "selfhst/paper.svg" Ink::OwnColours, stroke "modrinth-loaders/paper.svg" Ink::Of(PAPER);
    Purpur: "selfhst/purpur.svg" Ink::OwnColours, stroke "modrinth-loaders/purpur.svg" Ink::Of(PURPUR);
    Spigot: "thesvg/spigot.svg" Ink::OwnColours, stroke "modrinth-loaders/spigot.svg" Ink::Of(SPIGOT);
    Bukkit: "bukkit/bukkit.png" Ink::OwnColours, stroke "modrinth-loaders/bukkit.svg" Ink::Of(BUKKIT);
    Folia: "selfhst/folia.svg" Ink::OwnColours, stroke "modrinth-loaders/folia.svg" Ink::Of(FOLIA);
    Velocity: "selfhst/velocity.svg" Ink::OwnColours, stroke "outline/velocity.svg" Ink::Of(VELOCITY);
    BungeeCord: "thesvg/spigot.svg" Ink::OwnColours, stroke "modrinth-loaders/bungeecord.svg" Ink::Of(BUNGEECORD);
    Sponge: "sponge/sponge.svg" Ink::OwnColours, stroke "modrinth-loaders/sponge.svg" Ink::Of(SPONGE);
    Overwrite: "material-design-icons/autorenew.svg" Ink::Of(FILES);
    Keep: "material-design-icons/lock.svg" Ink::Of(YELLOW);
    Newer: "material-design-icons/arrow-up-bold-circle.svg" Ink::Of(BLUE);
    Unsaved: "material-design-icons/content-save.svg" Ink::Of(BLUE);
    Error: "material-design-icons/close-circle.svg" Ink::Of(RED);
    Done: "material-design-icons/check-circle.svg" Ink::Of(GREEN);
    Downloads: "material-design-icons/download.svg" Ink::Of(FILES);
    Follows: "material-design-icons/heart.svg" Ink::Of(PINK);
    Add: "material-design-icons/plus.svg" Ink::Of(GREEN);
    Settings: "material-design-icons/cog.svg" Ink::Of(FILES);
    Quit: "material-design-icons/exit-to-app.svg" Ink::Of(FILES);
    Details: "material-design-icons/magnify.svg" Ink::Of(FILES);
    Undo: "material-design-icons/undo.svg" Ink::Of(FILES);
    Busy: "material-design-icons/timer-sand.svg" Ink::Of(YELLOW);
    Held: "material-design-icons/hand-back-right.svg" Ink::Of(YELLOW);
    Remove: "material-design-icons/trash-can-outline.svg" Ink::Of(RED);
}

pub(crate) fn tint_of(icon: Icon) -> Option<Rgb> {
    let drawing = Drawing::of_icon(icon)?;
    let marks_a_node = !matches!(
        drawing,
        Drawing::Overwrite
            | Drawing::Keep
            | Drawing::Newer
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
            | Drawing::Remove
    );

    match drawing.art(IconSet::Stroke).1 {
        _ if !marks_a_node => None,
        Ink::Of(ink) => Some(ink),
        Ink::OfTheText | Ink::OwnColours => None,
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
            Icon::Platform => Self::Layers,
            Icon::Pack => Self::Clipboard,
            Icon::Fabric => Self::Fabric,
            Icon::PaperMc => Self::Paper,
            Icon::Spigot => Self::Spigot,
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
            Icon::Git => Self::Git,
            Icon::Maven => Self::Maven,
            Icon::Jenkins => Self::Jenkins,
            Icon::Hangar => Self::Hangar,
            Icon::Unsup => Self::Unsup,
            Icon::Client => Self::Client,
            Icon::Server => Self::Server,
            Icon::Packwiz => Self::Packwiz,
            Icon::Packweave => Self::Packweave,
            Icon::Mrpack => Self::Mrpack,
            Icon::PrismLauncher => Self::Prism,
            Icon::Url => Self::Download,
            Icon::Overwrite => Self::Overwrite,
            Icon::Keep => Self::Keep,
            Icon::Newer | Icon::Update => Self::Newer,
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
            Icon::Remove => Self::Remove,
            _ => return Self::of_platform_icon(icon),
        })
    }

    fn of_platform_icon(icon: Icon) -> Option<Drawing> {
        Some(match icon {
            Icon::MinecraftPlatform => Self::Minecraft,
            Icon::FabricPlatform => Self::Fabric,
            Icon::QuiltPlatform => Self::Quilt,
            Icon::NeoForgePlatform => Self::NeoForge,
            Icon::ForgePlatform => Self::Forge,
            Icon::PaperPlatform => Self::Paper,
            Icon::PurpurPlatform => Self::Purpur,
            Icon::SpigotPlatform => Self::Spigot,
            Icon::BukkitPlatform => Self::Bukkit,
            Icon::FoliaPlatform => Self::Folia,
            Icon::VelocityPlatform => Self::Velocity,
            Icon::BungeeCordPlatform => Self::BungeeCord,
            Icon::SpongePlatform => Self::Sponge,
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
