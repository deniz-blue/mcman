use mcman_io::relative_path::RelativePath;
use mcman_types::Side;

pub mod error;
pub mod index;
pub mod reader;
pub mod writer;

pub use error::MrpackError;
pub use index::{
    MrpackEnv, MrpackFile, MrpackGame, MrpackIndex, MrpackSupport, FORMAT_VERSION, INDEX_CHECKSUMS,
    INDEX_NAME,
};
pub use reader::MrpackReader;
pub use writer::{MrpackHeader, MrpackWriter};

pub struct MrpackOverride<R> {
    pub path: RelativePath,
    pub contents: R,
    pub executable: bool,
}

#[derive(Clone)]
pub struct MrpackOverrideEntry {
    pub name: RelativePath,
    pub path: RelativePath,
    pub side: Side,
    pub executable: bool,
}

const SHARED_OVERRIDES: &str = "overrides";
const CLIENT_OVERRIDES: &str = "client-overrides";
const SERVER_OVERRIDES: &str = "server-overrides";

pub fn override_directory(side: Side) -> &'static str {
    match side {
        Side::Both => SHARED_OVERRIDES,
        Side::Client => CLIENT_OVERRIDES,
        Side::Server => SERVER_OVERRIDES,
    }
}

pub fn override_path(name: &str) -> Option<(Side, &str)> {
    [Side::Both, Side::Client, Side::Server]
        .into_iter()
        .find_map(|side| Some((side, inside(name, override_directory(side))?)))
}

#[derive(Default)]
struct OverridesOfPath {
    shared: Option<MrpackOverrideEntry>,
    client: Option<MrpackOverrideEntry>,
    server: Option<MrpackOverrideEntry>,
}

impl OverridesOfPath {
    fn insert(&mut self, entry: MrpackOverrideEntry) {
        let slot = match entry.side {
            Side::Both => &mut self.shared,
            Side::Client => &mut self.client,
            Side::Server => &mut self.server,
        };
        *slot = Some(entry);
    }

    fn installed_entries(self) -> Vec<MrpackOverrideEntry> {
        let Self {
            shared,
            client,
            server,
        } = self;
        if client.is_none() && server.is_none() {
            return shared.into_iter().collect();
        }

        [(client, Side::Client), (server, Side::Server)]
            .into_iter()
            .filter_map(|(own, side)| {
                own.or_else(|| {
                    shared
                        .clone()
                        .map(|shared| MrpackOverrideEntry { side, ..shared })
                })
            })
            .collect()
    }
}

fn inside<'a>(name: &'a str, directory: &str) -> Option<&'a str> {
    name.strip_prefix(directory)?.strip_prefix('/')
}
