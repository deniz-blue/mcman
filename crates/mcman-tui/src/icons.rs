use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconSet {
    #[default]
    Emoji,
    NerdFont,
    Plain,
    Images,
}

// U+034F draws nothing and stays in the cell of the character before it.
macro_rules! told_apart_from_typed {
    ($emoji:literal) => {
        concat!($emoji, "\u{34f}")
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

            fn drawn(self) -> [&'static str; 4] {
                match self {
                    $(Self::$icon => [$emoji, $nerd, $plain, told_apart_from_typed!($emoji)],)*
                }
            }
        }
    };
}

// kitty draws a private-use glyph two cells wide only if a space or an en space is written after it.
icons! {
    FolderOpen: "📂" "\u{f07c}\u{2002}" "",
    FolderClosed: "📁" "\u{f07b}\u{2002}" "",
    CopiedFolder: "📥" "\u{f090}\u{2002}" "<-",
    Group: "📚" "\u{f24d}\u{2002}" "group",
    Pack: "🎒" "\u{f0b1}\u{2002}" "pack",
    Package: "🧺" "\u{f291}\u{2002}" "package",
    Target: "🎯" "\u{f140}\u{2002}" "builds",
    Include: "📎" "\u{f0c6}\u{2002}" "include",
    Jar: "📦" "\u{f487}\u{2002}" "",
    ResourcePack: "🎨" "\u{f1fc}\u{2002}" "",
    Shader: "✨" "\u{f0d0}\u{2002}" "",
    DataPack: "📜" "\u{f1c0}\u{2002}" "",
    Config: "📋" "\u{f1de}\u{2002}" "",
    PlainFile: "📄" "\u{f15b}\u{2002}" "",
    Image: "📷" "\u{f1c5}\u{2002}" "",
    Script: "📝" "\u{f121}\u{2002}" "",
    Archive: "🎁" "\u{f1c6}\u{2002}" "",
    ServerJar: "☕" "\u{f0f4}\u{2002}" "",
    Modrinth: "🟢" "\u{f06c}\u{2002}" "modrinth",
    CurseForge: "🔥" "\u{f06d}\u{2002}" "curseforge",
    Hangar: "🛫" "\u{f072}\u{2002}" "hangar",
    GitHub: "🐙" "\u{f09b}\u{2002}" "github",
    Maven: "🪶" "\u{f1b3}\u{2002}" "maven",
    Url: "🔗" "\u{f0c1}\u{2002}" "url",
    PaperMc: "📰" "\u{f1d8}\u{2002}" "papermc",
    Fabric: "🧵" "\u{f0c4}\u{2002}" "fabric",
    Client: "🎮" "\u{f11b}\u{2002}" "client",
    Server: "📡" "\u{f233}\u{2002}" "server",
    Overwrite: "🔄" "\u{f021}\u{2002}" "overwrite",
    Keep: "🔒" "\u{f023}\u{2002}" "keep",
    Newer: "🆙" "\u{f0aa}\u{2002}" "new",
    Pinned: "📌" "\u{f08d}\u{2002}" "pin",
    Unpinned: "🎈" "\u{f0c2}\u{2002}" "unpinned",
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

impl IconSet {
    pub const ALL: [IconSet; 4] = [Self::Emoji, Self::NerdFont, Self::Plain, Self::Images];

    pub fn name(self) -> &'static str {
        match self {
            Self::Emoji => "Emoji",
            Self::NerdFont => "Nerd Font",
            Self::Plain => "Plain",
            Self::Images => "Images",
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
}

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;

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
    fn an_image_icon_takes_the_room_of_its_emoji() {
        for icon in Icon::ALL {
            let drawn = IconSet::Images.icon(*icon);
            let emoji = IconSet::Emoji.icon(*icon);

            assert_ne!(drawn, emoji, "{icon:?}");
            assert_eq!(drawn.width(), emoji.width(), "{icon:?}");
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
