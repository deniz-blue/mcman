pub type Rgb = (u8, u8, u8);

pub fn hex((red, green, blue): Rgb) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

pub const BLACK: Rgb = (0, 0, 0);
pub const WHITE: Rgb = (255, 255, 255);
pub const ASSUMED_TEXT: Rgb = (208, 208, 208);

pub const ACCENT_ON_DARK: Rgb = (196, 167, 255);
pub const ACCENT_ON_LIGHT: Rgb = (104, 60, 180);

pub const FAILED_OR_REMOVED: Rgb = (239, 83, 80);
pub const DONE_OR_ADDED: Rgb = (102, 187, 106);
pub const PENDING_CHANGE: Rgb = (66, 165, 245);
pub const HELD_OR_WAITING: Rgb = (255, 202, 40);
pub const CHANGED_MARK: Rgb = (230, 196, 90);
pub const FOLLOWERS: Rgb = (240, 98, 146);

pub const TARGET_NODE: Rgb = (230, 196, 90);
pub const INCLUDE_NODE: Rgb = (161, 180, 248);
pub const GROUP_NODE: Rgb = (213, 156, 200);
pub const ADDON_NODE: Rgb = (137, 205, 195);
pub const PLATFORM_NODE: Rgb = (143, 208, 138);
pub const FILE_OR_CONTROL: Rgb = (139, 154, 171);

pub const OUTPUT_NAME: Rgb = (239, 233, 225);
pub const OUTPUT_DETAIL: Rgb = (117, 109, 99);
pub const OUTPUT_GUIDE: Rgb = (74, 68, 61);
pub const OUTPUT_PROGRESS: Rgb = (217, 161, 78);

pub const CURSEFORGE_BRAND: Rgb = (241, 100, 54);

// Each logo's own hue at one lightness (OKLCH 0.76, chroma at most 0.15). The red ones are
// muted further, so that only errors are red.
pub const MODRINTH: Rgb = (82, 205, 134);
pub const CURSEFORGE: Rgb = (255, 141, 106);
pub const GIT: Rgb = (233, 153, 136);
pub const MINECRAFT: Rgb = (76, 175, 80);
pub const GITHUB: Rgb = (172, 178, 183);
pub const HANGAR: Rgb = (131, 178, 254);
pub const MAVEN: Rgb = (218, 160, 158);
pub const JENKINS: Rgb = (218, 161, 151);
pub const UNSUP: Rgb = (93, 204, 127);
pub const CLIENT: Rgb = (127, 182, 240);
pub const SERVER: Rgb = (127, 208, 176);
pub const PACKWIZ: Rgb = (183, 154, 240);
pub const FABRIC: Rgb = (200, 172, 135);
pub const QUILT: Rgb = (200, 151, 250);
pub const NEOFORGE: Rgb = (244, 150, 101);
pub const FORGE: Rgb = (160, 169, 251);
pub const PAPER: Rgb = (172, 178, 183);
pub const PURPUR: Rgb = (185, 162, 238);
pub const SPIGOT: Rgb = (208, 171, 100);
pub const BUKKIT: Rgb = (229, 159, 108);
pub const FOLIA: Rgb = (137, 197, 107);
pub const VELOCITY: Rgb = (108, 190, 216);
pub const BUNGEECORD: Rgb = (195, 177, 113);
pub const SPONGE: Rgb = (198, 178, 75);
