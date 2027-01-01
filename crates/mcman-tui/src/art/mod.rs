use mcman_output::named_colors::{self as color, Rgb};

use crate::icons::{Icon, IconSet};

mod raster;
mod stamp;

pub(crate) use stamp::{overlay, stamp, stamp_within, IconArt};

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
    Folder: "material-icon-theme/folder.svg" Ink::Of(color::FILE_OR_CONTROL);
    FolderOpen: "material-icon-theme/folder-open.svg" Ink::Of(color::FILE_OR_CONTROL);
    Clipboard: "material-design-icons/clipboard-list-outline.svg" Ink::OfTheText;
    SettingsFile: "material-icon-theme/settings.svg" Ink::Of(color::FILE_OR_CONTROL);
    Toml: "material-icon-theme/toml.svg" Ink::Of(color::FILE_OR_CONTROL);
    Json: "material-icon-theme/json.svg" Ink::Of(color::FILE_OR_CONTROL);
    Yaml: "material-icon-theme/yaml.svg" Ink::Of(color::FILE_OR_CONTROL);
    Document: "material-icon-theme/document.svg" Ink::Of(color::FILE_OR_CONTROL);
    Readme: "material-icon-theme/readme.svg" Ink::Of(color::FILE_OR_CONTROL);
    ImageFile: "material-icon-theme/image.svg" Ink::Of(color::FILE_OR_CONTROL);
    Console: "material-icon-theme/console.svg" Ink::Of(color::FILE_OR_CONTROL);
    Zip: "material-icon-theme/zip.svg" Ink::Of(color::FILE_OR_CONTROL);
    Jar: "material-icon-theme/jar.svg" Ink::Of(color::FILE_OR_CONTROL);
    Javascript: "material-icon-theme/javascript.svg" Ink::Of(color::FILE_OR_CONTROL);
    Lua: "material-icon-theme/lua.svg" Ink::Of(color::FILE_OR_CONTROL);
    Log: "material-icon-theme/log.svg" Ink::Of(color::FILE_OR_CONTROL);
    Braces: "material-design-icons/code-braces.svg" Ink::Of(color::GROUP_NODE);
    Import: "material-design-icons/import.svg" Ink::Of(color::INCLUDE_NODE);
    Export: "material-design-icons/export.svg" Ink::Of(color::TARGET_NODE);
    Layers: "material-design-icons/layers-triple-outline.svg" Ink::Of(color::PLATFORM_NODE);
    Box: "material-design-icons/package-variant-closed.svg" Ink::Of(color::ADDON_NODE);
    Minecraft: "selfhst/minecraft.svg" Ink::OwnColours, stroke "tabler/brand-minecraft.svg" Ink::Of(color::MINECRAFT);
    Modrinth: "selfhst/modrinth.svg" Ink::OwnColours, stroke "simple-icons/modrinth.svg" Ink::Of(color::MODRINTH);
    CurseForge: "simple-icons/curseforge.svg" Ink::Of(color::CURSEFORGE_BRAND), stroke "outline/curseforge.svg" Ink::Of(color::CURSEFORGE);
    GitHub: "simple-icons/github.svg" Ink::OfTheText, stroke "tabler/brand-github.svg" Ink::Of(color::GITHUB);
    Git: "svg-logos/git.svg" Ink::OwnColours, stroke "tabler/brand-git.svg" Ink::Of(color::GIT);
    Download: "material-design-icons/download.svg" Ink::Of(color::FILE_OR_CONTROL), stroke "tabler/download.svg" Ink::Of(color::FILE_OR_CONTROL);
    Maven: "devicon/maven.png" Ink::OwnColours, stroke "outline/maven.svg" Ink::Of(color::MAVEN);
    Jenkins: "selfhst/jenkins.png" Ink::OwnColours, stroke "lucide-lab/tie-bow.svg" Ink::Of(color::JENKINS);
    Hangar: "hangar/hangar.png" Ink::OwnColours, stroke "outline/hangar.svg" Ink::Of(color::HANGAR);
    Unsup: "unsup/unsup.svg" Ink::OwnColours, stroke "outline/unsup.svg" Ink::Of(color::UNSUP);
    Client: "tabler/device-desktop.svg" Ink::Of(color::CLIENT);
    Server: "tabler/server.svg" Ink::Of(color::SERVER);
    Packwiz: "packwiz/packwiz.png" Ink::OwnColours, stroke "outline/packwiz.svg" Ink::Of(color::PACKWIZ);
    Packweave: "packweave/packweave.png" Ink::OwnColours, stroke "outline/packweave.svg" Ink::OfTheText;
    Mrpack: "mrpack/mrpack.png" Ink::OwnColours, stroke "outline/mrpack.svg" Ink::Of(color::MODRINTH);
    Prism: "prism/prism.svg" Ink::OwnColours, stroke "outline/prism.svg" Ink::OfTheText;
    Fabric: "fabric/fabric.png" Ink::OwnColours, stroke "modrinth-loaders/fabric.svg" Ink::Of(color::FABRIC);
    Quilt: "quilt/quilt.svg" Ink::OwnColours, stroke "modrinth-loaders/quilt.svg" Ink::Of(color::QUILT);
    NeoForge: "neoforge/neoforge.png" Ink::OwnColours, stroke "modrinth-loaders/neoforge.svg" Ink::Of(color::NEOFORGE);
    Forge: "forge/forge.jpg" Ink::OwnColours, stroke "modrinth-loaders/forge.svg" Ink::Of(color::FORGE);
    Paper: "selfhst/paper.svg" Ink::OwnColours, stroke "modrinth-loaders/paper.svg" Ink::Of(color::PAPER);
    Purpur: "selfhst/purpur.svg" Ink::OwnColours, stroke "modrinth-loaders/purpur.svg" Ink::Of(color::PURPUR);
    Spigot: "thesvg/spigot.svg" Ink::OwnColours, stroke "modrinth-loaders/spigot.svg" Ink::Of(color::SPIGOT);
    Bukkit: "bukkit/bukkit.png" Ink::OwnColours, stroke "modrinth-loaders/bukkit.svg" Ink::Of(color::BUKKIT);
    Folia: "selfhst/folia.svg" Ink::OwnColours, stroke "modrinth-loaders/folia.svg" Ink::Of(color::FOLIA);
    Velocity: "selfhst/velocity.svg" Ink::OwnColours, stroke "outline/velocity.svg" Ink::Of(color::VELOCITY);
    BungeeCord: "thesvg/spigot.svg" Ink::OwnColours, stroke "modrinth-loaders/bungeecord.svg" Ink::Of(color::BUNGEECORD);
    Sponge: "sponge/sponge.svg" Ink::OwnColours, stroke "modrinth-loaders/sponge.svg" Ink::Of(color::SPONGE);
    Overwrite: "material-design-icons/autorenew.svg" Ink::Of(color::FILE_OR_CONTROL);
    Keep: "material-design-icons/lock.svg" Ink::Of(color::HELD_OR_WAITING);
    Newer: "material-design-icons/arrow-up-bold-circle.svg" Ink::Of(color::PENDING_CHANGE);
    Unsaved: "material-design-icons/content-save.svg" Ink::Of(color::PENDING_CHANGE);
    Error: "material-design-icons/close-circle.svg" Ink::Of(color::FAILED_OR_REMOVED);
    Done: "material-design-icons/check-circle.svg" Ink::Of(color::DONE_OR_ADDED);
    Downloads: "material-design-icons/download.svg" Ink::Of(color::FILE_OR_CONTROL);
    Follows: "material-design-icons/heart.svg" Ink::Of(color::FOLLOWERS);
    Add: "material-design-icons/plus.svg" Ink::Of(color::DONE_OR_ADDED);
    Settings: "material-design-icons/cog.svg" Ink::Of(color::FILE_OR_CONTROL);
    Quit: "material-design-icons/exit-to-app.svg" Ink::Of(color::FILE_OR_CONTROL);
    Details: "material-design-icons/magnify.svg" Ink::Of(color::FILE_OR_CONTROL);
    Undo: "material-design-icons/undo.svg" Ink::Of(color::FILE_OR_CONTROL);
    Busy: "material-design-icons/timer-sand.svg" Ink::Of(color::HELD_OR_WAITING);
    Held: "material-design-icons/hand-back-right.svg" Ink::Of(color::HELD_OR_WAITING);
    Remove: "material-design-icons/trash-can-outline.svg" Ink::Of(color::FAILED_OR_REMOVED);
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
