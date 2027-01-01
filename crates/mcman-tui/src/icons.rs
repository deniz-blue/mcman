mod lookup;

use mcman_output::named_colors::{self as color, Rgb};
use serde::{Deserialize, Serialize};

use IconColor::{Fixed, Original, Text};

#[derive(Clone, Copy)]
pub(crate) enum IconColor {
    Original,
    Text,
    Fixed(Rgb),
}

#[derive(Clone, Copy)]
pub(crate) struct IconPicture {
    pub file: &'static [u8],
    pub color: IconColor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconSet {
    #[default]
    Emoji,
    NerdFont,
    Plain,
    #[serde(alias = "images")]
    Original,
    Stroke,
}

// U+034F draws nothing and stays in the cell of the character before it.
macro_rules! marked_for_an_image {
    ($emoji:literal, $marks:literal) => {
        concat!($emoji, $marks)
    };
}

macro_rules! icon_picture {
    ($file:literal $color:expr) => {
        IconPicture {
            file: include_bytes!(concat!("../art/", $file)),
            color: $color,
        }
    };
}

macro_rules! original_and_stroke {
    () => {
        None
    };
    ($file:literal $color:expr) => {
        Some([icon_picture!($file $color); 2])
    };
    ($file:literal $color:expr, $stroke_file:literal $stroke_color:expr) => {
        Some([
            icon_picture!($file $color),
            icon_picture!($stroke_file $stroke_color),
        ])
    };
}

macro_rules! tinting {
    () => {
        false
    };
    (tints_text) => {
        true
    };
}

macro_rules! icons {
    ($(
        $icon:ident: $emoji:literal $nerd:literal $plain:literal
        $(, $tints_text:ident)?
        $(, $file:literal $color:expr
            $(, stroke $stroke_file:literal $stroke_color:expr)?
        )?;
    )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($icon,)*
        }

        impl Icon {
            pub const ALL: &[Icon] = &[$(Self::$icon,)*];

            fn drawn(self) -> [&'static str; 5] {
                match self {
                    $(Self::$icon => [
                        $emoji,
                        $nerd,
                        $plain,
                        marked_for_an_image!($emoji, "\u{34f}"),
                        marked_for_an_image!($emoji, "\u{34f}\u{34f}"),
                    ],)*
                }
            }

            fn pictures(self) -> Option<[IconPicture; 2]> {
                match self {
                    $(Self::$icon => original_and_stroke!(
                        $($file $color $(, $stroke_file $stroke_color)?)?
                    ),)*
                }
            }

            fn tints_text(self) -> bool {
                match self {
                    $(Self::$icon => tinting!($($tints_text)?),)*
                }
            }
        }
    };
}

// kitty draws a private-use glyph two cells wide only if a space or an en space is written after it.
icons! {
    FolderOpen: "📂" "\u{f07c}\u{2002}" "dir", tints_text,
        "material-icon-theme/folder-open.svg" Fixed(color::FILE_OR_CONTROL);
    FolderClosed: "📁" "\u{f07b}\u{2002}" "dir", tints_text,
        "material-icon-theme/folder.svg" Fixed(color::FILE_OR_CONTROL);
    Group: "🧩" "\u{f0169}\u{2002}" "group", tints_text,
        "material-design-icons/code-braces.svg" Fixed(color::GROUP_NODE);
    Pack: "📋" "\u{f10d5}\u{2002}" "pack",
        "material-design-icons/clipboard-list-outline.svg" Text;
    Target: "📤" "\u{f0207}\u{2002}" "target", tints_text,
        "material-design-icons/export.svg" Fixed(color::TARGET_NODE);
    Platform: "🥞" "\u{f0f59}\u{2002}" "platform", tints_text,
        "material-design-icons/layers-triple-outline.svg" Fixed(color::PLATFORM_NODE);
    MinecraftPlatform: "🟩" "\u{f0373}\u{2002}" "platform", tints_text,
        "selfhst/minecraft.svg" Original,
        stroke "tabler/brand-minecraft.svg" Fixed(color::MINECRAFT);
    BukkitPlatform: "🪣" "\u{f11b}\u{2002}" "platform", tints_text,
        "bukkit/bukkit.png" Original,
        stroke "modrinth-loaders/bukkit.svg" Fixed(color::BUKKIT);
    SpigotPlatform: "🚰" "\u{f11b}\u{2002}" "platform", tints_text,
        "thesvg/spigot.svg" Original,
        stroke "modrinth-loaders/spigot.svg" Fixed(color::SPIGOT);
    PaperPlatform: "📰" "\u{f11b}\u{2002}" "platform", tints_text,
        "selfhst/paper.svg" Original,
        stroke "modrinth-loaders/paper.svg" Fixed(color::PAPER);
    PurpurPlatform: "🟪" "\u{f11b}\u{2002}" "platform", tints_text,
        "selfhst/purpur.svg" Original,
        stroke "modrinth-loaders/purpur.svg" Fixed(color::PURPUR);
    FoliaPlatform: "🍃" "\u{f11b}\u{2002}" "platform", tints_text,
        "selfhst/folia.svg" Original,
        stroke "modrinth-loaders/folia.svg" Fixed(color::FOLIA);
    SpongePlatform: "🧽" "\u{f11b}\u{2002}" "platform", tints_text,
        "sponge/sponge.svg" Original,
        stroke "modrinth-loaders/sponge.svg" Fixed(color::SPONGE);
    VelocityPlatform: "💨" "\u{f11b}\u{2002}" "platform", tints_text,
        "selfhst/velocity.svg" Original,
        stroke "outline/velocity.svg" Fixed(color::VELOCITY);
    BungeeCordPlatform: "🪢" "\u{f11b}\u{2002}" "platform", tints_text,
        "thesvg/spigot.svg" Original,
        stroke "modrinth-loaders/bungeecord.svg" Fixed(color::BUNGEECORD);
    FabricPlatform: "🧵" "\u{f11b}\u{2002}" "platform", tints_text,
        "fabric/fabric.png" Original,
        stroke "modrinth-loaders/fabric.svg" Fixed(color::FABRIC);
    QuiltPlatform: "🧶" "\u{f11b}\u{2002}" "platform", tints_text,
        "quilt/quilt.svg" Original,
        stroke "modrinth-loaders/quilt.svg" Fixed(color::QUILT);
    NeoForgePlatform: "🦊" "\u{f11b}\u{2002}" "platform", tints_text,
        "neoforge/neoforge.png" Original,
        stroke "modrinth-loaders/neoforge.svg" Fixed(color::NEOFORGE);
    ForgePlatform: "🔩" "\u{f11b}\u{2002}" "platform", tints_text,
        "forge/forge.jpg" Original,
        stroke "modrinth-loaders/forge.svg" Fixed(color::FORGE);
    Meta: "🔖" "\u{f02e}\u{2002}" "";
    Build: "🔨" "\u{f0ad}\u{2002}" "";
    Run: "⚡" "\u{f120}\u{2002}" "run";
    Selected: "📄" "\u{f15b}\u{2002}" "select";
    Unknown: "❓" "\u{f128}\u{2002}" "?";
    Include: "📥" "\u{f02fa}\u{2002}" "include", tints_text,
        "material-design-icons/import.svg" Fixed(color::INCLUDE_NODE);
    Box: "📦" "\u{f487}\u{2002}" "use", tints_text,
        "material-design-icons/package-variant-closed.svg" Fixed(color::ADDON_NODE);
    Jar: "🫙" "\u{e738}\u{2002}" "jar", tints_text,
        "material-icon-theme/jar.svg" Fixed(color::FILE_OR_CONTROL);
    Config: "🪛" "\u{f1de}\u{2002}" "", tints_text,
        "material-icon-theme/settings.svg" Fixed(color::FILE_OR_CONTROL);
    PlainFile: "📄" "\u{f15b}\u{2002}" "", tints_text,
        "material-icon-theme/document.svg" Fixed(color::FILE_OR_CONTROL);
    Image: "📷" "\u{f1c5}\u{2002}" "", tints_text,
        "material-icon-theme/image.svg" Fixed(color::FILE_OR_CONTROL);
    Script: "📝" "\u{f121}\u{2002}" "", tints_text,
        "material-icon-theme/console.svg" Fixed(color::FILE_OR_CONTROL);
    Archive: "🎁" "\u{f1c6}\u{2002}" "", tints_text,
        "material-icon-theme/zip.svg" Fixed(color::FILE_OR_CONTROL);
    TomlFile: "🪛" "\u{f1de}\u{2002}" "", tints_text,
        "material-icon-theme/toml.svg" Fixed(color::FILE_OR_CONTROL);
    JsonFile: "🪛" "\u{f1de}\u{2002}" "", tints_text,
        "material-icon-theme/json.svg" Fixed(color::FILE_OR_CONTROL);
    YamlFile: "🪛" "\u{f1de}\u{2002}" "", tints_text,
        "material-icon-theme/yaml.svg" Fixed(color::FILE_OR_CONTROL);
    TextFile: "🪛" "\u{f1de}\u{2002}" "", tints_text,
        "material-icon-theme/document.svg" Fixed(color::FILE_OR_CONTROL);
    JavascriptFile: "📝" "\u{f121}\u{2002}" "", tints_text,
        "material-icon-theme/javascript.svg" Fixed(color::FILE_OR_CONTROL);
    LuaFile: "📝" "\u{f121}\u{2002}" "", tints_text,
        "material-icon-theme/lua.svg" Fixed(color::FILE_OR_CONTROL);
    CodeFile: "📝" "\u{f121}\u{2002}" "", tints_text,
        "material-icon-theme/document.svg" Fixed(color::FILE_OR_CONTROL);
    TarGzOr7z: "🎁" "\u{f1c6}\u{2002}" "", tints_text,
        "material-icon-theme/document.svg" Fixed(color::FILE_OR_CONTROL);
    MarkdownFile: "📄" "\u{f15b}\u{2002}" "", tints_text,
        "material-icon-theme/readme.svg" Fixed(color::FILE_OR_CONTROL);
    LogFile: "📄" "\u{f15b}\u{2002}" "", tints_text,
        "material-icon-theme/log.svg" Fixed(color::FILE_OR_CONTROL);
    BatchFile: "📄" "\u{f15b}\u{2002}" "", tints_text,
        "material-icon-theme/console.svg" Fixed(color::FILE_OR_CONTROL);
    Modrinth: "🟢" "\u{f06c}\u{2002}" "modrinth", tints_text,
        "selfhst/modrinth.svg" Original,
        stroke "simple-icons/modrinth.svg" Fixed(color::MODRINTH);
    CurseForge: "🔥" "\u{f06d}\u{2002}" "curseforge", tints_text,
        "simple-icons/curseforge.svg" Fixed(color::CURSEFORGE_BRAND),
        stroke "outline/curseforge.svg" Fixed(color::CURSEFORGE);
    PrismLauncher: "🔷" "\u{f219}\u{2002}" "prism",
        "prism/prism.svg" Original,
        stroke "outline/prism.svg" Text;
    Hangar: "🛫" "\u{f072}\u{2002}" "hangar", tints_text,
        "hangar/hangar.png" Original,
        stroke "outline/hangar.svg" Fixed(color::HANGAR);
    GitHub: "🐙" "\u{f09b}\u{2002}" "github", tints_text,
        "simple-icons/github.svg" Text,
        stroke "tabler/brand-github.svg" Fixed(color::GITHUB);
    Git: "🌿" "\u{e702}\u{2002}" "git", tints_text,
        "svg-logos/git.svg" Original,
        stroke "tabler/brand-git.svg" Fixed(color::GIT);
    Maven: "🪶" "\u{f1b3}\u{2002}" "maven", tints_text,
        "devicon/maven.png" Original,
        stroke "outline/maven.svg" Fixed(color::MAVEN);
    Url: "🔗" "\u{f0c1}\u{2002}" "url", tints_text,
        "material-design-icons/download.svg" Fixed(color::FILE_OR_CONTROL),
        stroke "tabler/download.svg" Fixed(color::FILE_OR_CONTROL);
    PaperMc: "📰" "\u{f1d8}\u{2002}" "papermc", tints_text,
        "selfhst/paper.svg" Original,
        stroke "modrinth-loaders/paper.svg" Fixed(color::PAPER);
    Fabric: "🧵" "\u{f0c4}\u{2002}" "fabric", tints_text,
        "fabric/fabric.png" Original,
        stroke "modrinth-loaders/fabric.svg" Fixed(color::FABRIC);
    Jenkins: "🤵" "\u{e767}\u{2002}" "jenkins", tints_text,
        "selfhst/jenkins.png" Original,
        stroke "lucide-lab/tie-bow.svg" Fixed(color::JENKINS);
    Spigot: "🚰" "\u{f043}\u{2002}" "spigot", tints_text,
        "thesvg/spigot.svg" Original,
        stroke "modrinth-loaders/spigot.svg" Fixed(color::SPIGOT);
    Unsup: "🔁" "\u{f079}\u{2002}" "unsup", tints_text,
        "unsup/unsup.svg" Original,
        stroke "outline/unsup.svg" Fixed(color::UNSUP);
    Client: "💻" "\u{f108}\u{2002}" "client", tints_text,
        "tabler/device-desktop.svg" Fixed(color::CLIENT);
    Server: "📡" "\u{f233}\u{2002}" "server", tints_text,
        "tabler/server.svg" Fixed(color::SERVER);
    Packwiz: "🧙" "\u{f1477}\u{2002}" "packwiz", tints_text,
        "packwiz/packwiz.png" Original,
        stroke "outline/packwiz.svg" Fixed(color::PACKWIZ);
    Packweave: "🧺" "\u{f291}\u{2002}" "packweave",
        "packweave/packweave.png" Original,
        stroke "outline/packweave.svg" Text;
    Mrpack: "🥸" "\u{f15de}\u{2002}" "mrpack", tints_text,
        "mrpack/mrpack.png" Original,
        stroke "outline/mrpack.svg" Fixed(color::MODRINTH);
    Overwrite: "🔄" "\u{f021}\u{2002}" "overwrite",
        "material-design-icons/autorenew.svg" Fixed(color::FILE_OR_CONTROL);
    Keep: "🔒" "\u{f023}\u{2002}" "keep",
        "material-design-icons/lock.svg" Fixed(color::HELD_OR_WAITING);
    Newer: "🆙" "\u{f0aa}\u{2002}" "new",
        "material-design-icons/arrow-up-bold-circle.svg" Fixed(color::PENDING_CHANGE);
    Unsaved: "💾" "\u{f0c7}\u{2002}" "unsaved",
        "material-design-icons/content-save.svg" Fixed(color::PENDING_CHANGE);
    Error: "❌" "\u{f057}\u{2002}" "!",
        "material-design-icons/close-circle.svg" Fixed(color::FAILED_OR_REMOVED);
    Done: "✅" "\u{f058}\u{2002}" "ok",
        "material-design-icons/check-circle.svg" Fixed(color::DONE_OR_ADDED);
    Busy: "⏳" "\u{f252}\u{2002}" "...",
        "material-design-icons/timer-sand.svg" Fixed(color::HELD_OR_WAITING);
    Marked: "✅" "\u{f046}\u{2002}" "*",
        "material-design-icons/check-circle.svg" Fixed(color::DONE_OR_ADDED);
    Held: "✋" "\u{f047}\u{2002}" "~",
        "material-design-icons/hand-back-right.svg" Fixed(color::HELD_OR_WAITING);
    Downloads: "🔽" "\u{f019}\u{2002}" "dl",
        "material-design-icons/download.svg" Fixed(color::FILE_OR_CONTROL);
    Follows: "💗" "\u{f004}\u{2002}" "follows",
        "material-design-icons/heart.svg" Fixed(color::FOLLOWERS);
    Add: "➕" "\u{f067}\u{2002}" "add",
        "material-design-icons/plus.svg" Fixed(color::DONE_OR_ADDED);
    Update: "🆙" "\u{f0aa}\u{2002}" "update",
        "material-design-icons/arrow-up-bold-circle.svg" Fixed(color::PENDING_CHANGE);
    Remove: "🚮" "\u{f1f8}\u{2002}" "remove",
        "material-design-icons/trash-can-outline.svg" Fixed(color::FAILED_OR_REMOVED);
    Details: "🔍" "\u{f002}\u{2002}" "details",
        "material-design-icons/magnify.svg" Fixed(color::FILE_OR_CONTROL);
    Save: "💾" "\u{f0c7}\u{2002}" "save",
        "material-design-icons/content-save.svg" Fixed(color::PENDING_CHANGE);
    Undo: "⏪" "\u{f0e2}\u{2002}" "undo",
        "material-design-icons/undo.svg" Fixed(color::FILE_OR_CONTROL);
    Settings: "🔧" "\u{f013}\u{2002}" "settings",
        "material-design-icons/cog.svg" Fixed(color::FILE_OR_CONTROL);
    Quit: "🚪" "\u{f08b}\u{2002}" "quit",
        "material-design-icons/exit-to-app.svg" Fixed(color::FILE_OR_CONTROL);
    Opened: "▾" "▾" "v";
    Closed: "▸" "▸" ">";
    Guide: "│" "│" "|";
    Next: "›" "›" ">";
    Chosen: "✅" "\u{f00c}\u{2002}" "*",
        "material-design-icons/check-circle.svg" Fixed(color::DONE_OR_ADDED);
    Prompt: "❯" "❯" ">";
}

impl Icon {
    pub fn text_tint(self) -> Option<Rgb> {
        match self.picture(IconSet::Stroke)?.color {
            IconColor::Fixed(color) if self.tints_text() => Some(color),
            IconColor::Fixed(_) | IconColor::Original | IconColor::Text => None,
        }
    }

    pub(crate) fn picture(self, set: IconSet) -> Option<IconPicture> {
        let [original, stroke] = self.pictures()?;

        Some(if set == IconSet::Stroke {
            stroke
        } else {
            original
        })
    }
}

impl IconSet {
    pub const ALL: [IconSet; 5] = [
        Self::Emoji,
        Self::NerdFont,
        Self::Plain,
        Self::Original,
        Self::Stroke,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Emoji => "Emoji",
            Self::NerdFont => "Nerd Font",
            Self::Plain => "Plain",
            Self::Original => "Original",
            Self::Stroke => "Stroke",
        }
    }

    pub fn icon(self, icon: Icon) -> &'static str {
        icon.drawn()[self as usize]
    }

    pub fn before(self, icon: Icon, text: &str) -> String {
        match self.icon(icon) {
            "" => text.to_owned(),
            icon => format!("{icon} {text}"),
        }
    }

    pub fn dot(self) -> &'static str {
        match self {
            Self::Plain => "*",
            Self::Emoji | Self::NerdFont | Self::Original | Self::Stroke => "●",
        }
    }

    pub fn has_pictures(self) -> bool {
        self != Self::Plain
    }

    pub fn is_drawn_as_images(self) -> bool {
        matches!(self, Self::Original | Self::Stroke)
    }
}

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;
    use crate::art::Drawing;

    const DRAWN_AS_LINES: [Icon; 5] = [
        Icon::Opened,
        Icon::Closed,
        Icon::Guide,
        Icon::Next,
        Icon::Prompt,
    ];

    #[test]
    fn every_emoji_is_one_code_point_two_cells_wide() {
        for icon in Icon::ALL {
            if DRAWN_AS_LINES.contains(icon) {
                continue;
            }
            let emoji = IconSet::Emoji.icon(*icon);

            assert_eq!(emoji.chars().count(), 1, "{icon:?}");
            assert_eq!(emoji.width(), 2, "{icon:?}");
        }
    }

    #[test]
    fn an_image_icon_takes_the_room_of_its_emoji_and_says_which_set_draws_it() {
        for icon in Icon::ALL {
            let original = IconSet::Original.icon(*icon);
            let stroke = IconSet::Stroke.icon(*icon);
            let emoji = IconSet::Emoji.icon(*icon);

            assert_ne!(original, emoji, "{icon:?}");
            assert_ne!(stroke, emoji, "{icon:?}");
            assert_ne!(original, stroke, "{icon:?}");
            assert_eq!(original.width(), emoji.width(), "{icon:?}");
            assert_eq!(stroke.width(), emoji.width(), "{icon:?}");
        }
    }

    #[test]
    fn icons_that_share_an_emoji_are_drawn_the_same() {
        for icon in Icon::ALL {
            for other in Icon::ALL {
                let shared = IconSet::Emoji.icon(*icon) == IconSet::Emoji.icon(*other);
                let drawn = (Drawing::of_icon(*icon), Drawing::of_icon(*other));

                if let (true, (Some(one), Some(two))) = (shared, drawn) {
                    assert_eq!(one, two, "{icon:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn every_nerd_glyph_is_padded_to_two_cells_and_every_plain_one_is_ascii() {
        for icon in Icon::ALL {
            let drawn = IconSet::NerdFont.icon(*icon);

            if !DRAWN_AS_LINES.contains(icon) {
                assert_eq!(drawn.chars().count(), 2, "{icon:?}");
                assert_eq!(drawn.width(), 2, "{icon:?}");
            }
            assert!(IconSet::Plain.icon(*icon).is_ascii(), "{icon:?}");
        }
    }
}
