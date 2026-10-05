use crate::platform::Side;

pub mod error;
pub mod index;
pub mod reader;
pub mod writer;

pub use error::MrpackError;
pub use index::{
    MrpackEnv, MrpackFile, MrpackIndex, MrpackSupport, FORMAT_VERSION, GAME, INDEX_CHECKSUMS,
    INDEX_NAME,
};
pub use reader::{MrpackOverride, MrpackReader};
pub use writer::{MrpackHeader, MrpackWriter};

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

fn override_path(name: &str, side: Option<Side>) -> Option<(&str, bool)> {
    if let Some(path) = inside(name, SHARED_OVERRIDES) {
        return Some((path, false));
    }

    inside(name, override_directory(Some(side?))).map(|path| (path, true))
}

fn inside<'a>(name: &'a str, directory: &str) -> Option<&'a str> {
    name.strip_prefix(directory)?.strip_prefix('/')
}
