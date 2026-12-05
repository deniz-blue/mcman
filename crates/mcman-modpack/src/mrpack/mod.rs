use mcman_io::relative_path::RelativePath;
use mcman_types::Side;

pub mod error;
pub mod index;
pub mod reader;
pub mod writer;

pub use error::MrpackError;
pub use index::{
    MrpackEnv, MrpackFile, MrpackIndex, MrpackSupport, FORMAT_VERSION, GAME, INDEX_CHECKSUMS,
    INDEX_NAME,
};
pub use reader::MrpackReader;
pub use writer::{MrpackHeader, MrpackWriter};

pub struct MrpackOverride<R> {
    pub path: RelativePath,
    pub contents: R,
    pub executable: bool,
}

pub struct MrpackOverrideEntry {
    pub name: RelativePath,
    pub path: RelativePath,
    pub executable: bool,
}

const SHARED_OVERRIDES: &str = "overrides";
const CLIENT_OVERRIDES: &str = "client-overrides";
const SERVER_OVERRIDES: &str = "server-overrides";

pub fn override_directory(side: Option<Side>) -> &'static str {
    match side {
        None => SHARED_OVERRIDES,
        Some(Side::Client) => CLIENT_OVERRIDES,
        Some(Side::Server) => SERVER_OVERRIDES,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverrideFolder {
    Shared,
    Side,
}

fn override_path(name: &str, side: Option<Side>) -> Option<(OverrideFolder, &str)> {
    if let Some(path) = inside(name, SHARED_OVERRIDES) {
        return Some((OverrideFolder::Shared, path));
    }

    inside(name, override_directory(Some(side?))).map(|path| (OverrideFolder::Side, path))
}

fn inside<'a>(name: &'a str, directory: &str) -> Option<&'a str> {
    name.strip_prefix(directory)?.strip_prefix('/')
}
