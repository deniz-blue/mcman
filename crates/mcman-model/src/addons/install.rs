use mcman_kdl::{AllowedValue, EntryDescription, Reader, ValueKind};
use serde::{Deserialize, Serialize};

pub(super) const INSTALL: EntryDescription = EntryDescription::new(
    "install",
    ValueKind::OneOf(&[
        AllowedValue::new(InstallKind::Server.name(), "a server, ready to start"),
        AllowedValue::new(InstallKind::Client.name(), "a launcher's game folder"),
    ]),
    "Install a server or a client",
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallKind {
    Server,
    Client,
}

impl InstallKind {
    pub const ALL: [Self; 2] = [Self::Server, Self::Client];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Client => "client",
        }
    }

    pub(super) fn read(reader: &mut Reader, loader: &str) -> Self {
        let written = reader.argument_needed_when(&INSTALL, true);
        let install = Self::ALL
            .into_iter()
            .find(|install| Some(install.name()) == written.as_deref());

        install.unwrap_or_else(|| {
            reader.reject(format!(
                "write `use {loader} server` or `use {loader} client`"
            ));
            Self::Server
        })
    }
}
