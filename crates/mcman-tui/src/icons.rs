use mcman_model::{manifest::TargetType, platform::PlatformKind};
use serde::{Deserialize, Serialize};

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

macro_rules! icons {
    ($($icon:ident: $emoji:literal $nerd:literal $plain:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        }
    };
}

// kitty draws a private-use glyph two cells wide only if a space or an en space is written after it.
icons! {
    FolderOpen: "📂" "\u{f07c}\u{2002}" "dir",
    FolderClosed: "📁" "\u{f07b}\u{2002}" "dir",
    Group: "🧩" "\u{f0169}\u{2002}" "group",
    Pack: "📋" "\u{f10d5}\u{2002}" "pack",
    Target: "📤" "\u{f0207}\u{2002}" "target",
    Platform: "🥞" "\u{f0f59}\u{2002}" "platform",
    MinecraftPlatform: "🟩" "\u{f0373}\u{2002}" "platform",
    BukkitPlatform: "🪣" "\u{f11b}\u{2002}" "platform",
    SpigotPlatform: "🚰" "\u{f11b}\u{2002}" "platform",
    PaperPlatform: "📰" "\u{f11b}\u{2002}" "platform",
    PurpurPlatform: "🟪" "\u{f11b}\u{2002}" "platform",
    FoliaPlatform: "🍃" "\u{f11b}\u{2002}" "platform",
    SpongePlatform: "🧽" "\u{f11b}\u{2002}" "platform",
    VelocityPlatform: "💨" "\u{f11b}\u{2002}" "platform",
    BungeeCordPlatform: "🪢" "\u{f11b}\u{2002}" "platform",
    FabricPlatform: "🧵" "\u{f11b}\u{2002}" "platform",
    QuiltPlatform: "🧶" "\u{f11b}\u{2002}" "platform",
    NeoForgePlatform: "🦊" "\u{f11b}\u{2002}" "platform",
    ForgePlatform: "🔩" "\u{f11b}\u{2002}" "platform",
    Meta: "🔖" "\u{f02e}\u{2002}" "",
    Build: "🔨" "\u{f0ad}\u{2002}" "",
    Run: "⚡" "\u{f120}\u{2002}" "run",
    Selected: "📄" "\u{f15b}\u{2002}" "select",
    Unknown: "❓" "\u{f128}\u{2002}" "?",
    Include: "📥" "\u{f02fa}\u{2002}" "include",
    Box: "📦" "\u{f487}\u{2002}" "use",
    Jar: "🫙" "\u{e738}\u{2002}" "jar",
    Config: "🪛" "\u{f1de}\u{2002}" "",
    PlainFile: "📄" "\u{f15b}\u{2002}" "",
    Image: "📷" "\u{f1c5}\u{2002}" "",
    Script: "📝" "\u{f121}\u{2002}" "",
    Archive: "🎁" "\u{f1c6}\u{2002}" "",
    Modrinth: "🟢" "\u{f06c}\u{2002}" "modrinth",
    CurseForge: "🔥" "\u{f06d}\u{2002}" "curseforge",
    PrismLauncher: "🔷" "\u{f219}\u{2002}" "prism",
    Hangar: "🛫" "\u{f072}\u{2002}" "hangar",
    GitHub: "🐙" "\u{f09b}\u{2002}" "github",
    Git: "🌿" "\u{e702}\u{2002}" "git",
    Maven: "🪶" "\u{f1b3}\u{2002}" "maven",
    Url: "🔗" "\u{f0c1}\u{2002}" "url",
    PaperMc: "📰" "\u{f1d8}\u{2002}" "papermc",
    Fabric: "🧵" "\u{f0c4}\u{2002}" "fabric",
    Jenkins: "🤵" "\u{e767}\u{2002}" "jenkins",
    Spigot: "🚰" "\u{f043}\u{2002}" "spigot",
    Unsup: "🔁" "\u{f079}\u{2002}" "unsup",
    Client: "💻" "\u{f108}\u{2002}" "client",
    Server: "📡" "\u{f233}\u{2002}" "server",
    Packwiz: "🧙" "\u{f1477}\u{2002}" "packwiz",
    Packweave: "🧺" "\u{f291}\u{2002}" "packweave",
    Mrpack: "🥸" "\u{f15de}\u{2002}" "mrpack",
    Overwrite: "🔄" "\u{f021}\u{2002}" "overwrite",
    Keep: "🔒" "\u{f023}\u{2002}" "keep",
    Newer: "🆙" "\u{f0aa}\u{2002}" "new",
    Unsaved: "💾" "\u{f0c7}\u{2002}" "unsaved",
    Error: "❌" "\u{f057}\u{2002}" "!",
    Done: "✅" "\u{f058}\u{2002}" "ok",
    Busy: "⏳" "\u{f252}\u{2002}" "...",
    Marked: "✅" "\u{f046}\u{2002}" "*",
    Held: "✋" "\u{f047}\u{2002}" "~",
    Downloads: "🔽" "\u{f019}\u{2002}" "dl",
    Follows: "💗" "\u{f004}\u{2002}" "follows",
    Add: "➕" "\u{f067}\u{2002}" "add",
    Update: "🆙" "\u{f0aa}\u{2002}" "update",
    Remove: "remove" "\u{f1f8}\u{2002}" "remove",
    Details: "🔍" "\u{f002}\u{2002}" "details",
    Save: "💾" "\u{f0c7}\u{2002}" "save",
    Undo: "⏪" "\u{f0e2}\u{2002}" "undo",
    Settings: "🔧" "\u{f013}\u{2002}" "settings",
    Quit: "🚪" "\u{f08b}\u{2002}" "quit",
    Opened: "▾" "▾" "v",
    Closed: "▸" "▸" ">",
    Guide: "│" "│" "|",
    Next: "›" "›" ">",
    Chosen: "✅" "\u{f00c}\u{2002}" "*",
    Prompt: "❯" "❯" ">",
}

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
            if DRAWN_AS_LINES.contains(icon) || *icon == Icon::Remove {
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
