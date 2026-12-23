use crate::icons::Icon;

mod raster;
mod stamp;

pub(crate) use stamp::{overlay, stamp, IconArt};

const GREY: &str = "#90a4ae";
const RED: &str = "#ef5350";
const GREEN: &str = "#66bb6a";
const BLUE: &str = "#42a5f5";
const YELLOW: &str = "#ffca28";

#[derive(Clone, Copy)]
enum Ink {
    OwnColours,
    Of(&'static str),
    Foreground,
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
    Folder: "material-icon-theme/folder" Ink::OwnColours,
    FolderOpen: "material-icon-theme/folder-open" Ink::OwnColours,
    FolderDownload: "material-icon-theme/folder-download" Ink::OwnColours,
    FolderStack: "material-icon-theme/folder-stack" Ink::OwnColours,
    FolderPackages: "material-icon-theme/folder-packages" Ink::OwnColours,
    FolderInclude: "material-icon-theme/folder-include" Ink::OwnColours,
    Minecraft: "material-icon-theme/minecraft" Ink::OwnColours,
    Fabric: "material-icon-theme/minecraft-fabric" Ink::OwnColours,
    Shader: "material-icon-theme/shader" Ink::OwnColours,
    Database: "material-icon-theme/database" Ink::OwnColours,
    SettingsFile: "material-icon-theme/settings" Ink::OwnColours,
    Toml: "material-icon-theme/toml" Ink::OwnColours,
    Json: "material-icon-theme/json" Ink::OwnColours,
    Yaml: "material-icon-theme/yaml" Ink::OwnColours,
    Document: "material-icon-theme/document" Ink::OwnColours,
    Readme: "material-icon-theme/readme" Ink::OwnColours,
    ImageFile: "material-icon-theme/image" Ink::OwnColours,
    Console: "material-icon-theme/console" Ink::OwnColours,
    Zip: "material-icon-theme/zip" Ink::OwnColours,
    Jar: "material-icon-theme/jar" Ink::OwnColours,
    Javascript: "material-icon-theme/javascript" Ink::OwnColours,
    Lua: "material-icon-theme/lua" Ink::OwnColours,
    Log: "material-icon-theme/log" Ink::OwnColours,
    Modrinth: "simple-icons/modrinth" Ink::Of("#00af5c"),
    CurseForge: "simple-icons/curseforge" Ink::Of("#f16436"),
    GitHub: "simple-icons/github" Ink::Foreground,
    Maven: "simple-icons/apachemaven" Ink::Of("#c71a36"),
    Link: "material-design-icons/link-variant" Ink::Of(GREY),
    Client: "material-design-icons/monitor" Ink::Of(BLUE),
    Server: "material-design-icons/server" Ink::Of("#ffa726"),
    Overwrite: "material-design-icons/autorenew" Ink::Of(GREY),
    Keep: "material-design-icons/lock" Ink::Of(YELLOW),
    Newer: "material-design-icons/arrow-up-bold-circle" Ink::Of(BLUE),
    Pinned: "material-design-icons/pin" Ink::Of(RED),
    Unpinned: "material-design-icons/balloon" Ink::Of("#ba68c8"),
    Unsaved: "material-design-icons/content-save" Ink::Of(BLUE),
    Error: "material-design-icons/close-circle" Ink::Of(RED),
    Done: "material-design-icons/check-circle" Ink::Of(GREEN),
    Downloads: "material-design-icons/download" Ink::Of(GREY),
    Follows: "material-design-icons/heart" Ink::Of("#f06292"),
    Add: "material-design-icons/plus" Ink::Of(GREEN),
    Settings: "material-design-icons/cog" Ink::Of(GREY),
    Quit: "material-design-icons/exit-to-app" Ink::Of(GREY),
    Details: "material-design-icons/magnify" Ink::Of(GREY),
    Undo: "material-design-icons/undo" Ink::Of(GREY),
    Busy: "material-design-icons/timer-sand" Ink::Of(YELLOW),
    Held: "material-design-icons/hand-back-right" Ink::Of(YELLOW),
    ResourcePack: "material-design-icons/palette" Ink::Of("#ba68c8"),
    Target: "material-design-icons/target" Ink::Of(RED),
}

impl Drawing {
    pub(crate) fn of_icon(icon: Icon) -> Option<Drawing> {
        Some(match icon {
            Icon::FolderOpen => Self::FolderOpen,
            Icon::FolderClosed => Self::Folder,
            Icon::CopiedFolder => Self::FolderDownload,
            Icon::Group => Self::FolderStack,
            Icon::Package => Self::FolderPackages,
            Icon::Include => Self::FolderInclude,
            Icon::Pack => Self::Minecraft,
            Icon::Fabric => Self::Fabric,
            Icon::Shader => Self::Shader,
            Icon::DataPack => Self::Database,
            Icon::Config => Self::SettingsFile,
            Icon::PlainFile => Self::Document,
            Icon::Image => Self::ImageFile,
            Icon::Script => Self::Console,
            Icon::Archive => Self::Zip,
            Icon::ServerJar => Self::Jar,
            Icon::Modrinth => Self::Modrinth,
            Icon::CurseForge => Self::CurseForge,
            Icon::GitHub => Self::GitHub,
            Icon::Maven => Self::Maven,
            Icon::Url => Self::Link,
            Icon::Client => Self::Client,
            Icon::Server => Self::Server,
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
            Icon::ResourcePack => Self::ResourcePack,
            Icon::Target => Self::Target,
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
