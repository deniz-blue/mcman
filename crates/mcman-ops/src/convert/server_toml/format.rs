use std::collections::BTreeMap;

use mcman_model::{addons::channel::Channel, satisfies::LATEST};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct ServerToml {
    #[serde(default)]
    pub name: String,
    pub mc_version: VersionOrLatest,
    #[serde(default)]
    pub jar: TomlJar,
    #[serde(flatten)]
    pub addons: Addons,
    #[serde(flatten)]
    pub unmapped: toml::Table,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Addons {
    pub mods: Vec<TomlDownload>,
    pub plugins: Vec<TomlDownload>,
    pub clientsidemods: Vec<ClientSideMod>,
    pub worlds: BTreeMap<String, World>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct World {
    pub datapacks: Vec<TomlDownload>,
    #[serde(flatten)]
    pub unmapped: toml::Table,
}

#[derive(Deserialize)]
pub(super) struct ClientSideMod {
    #[serde(flatten)]
    pub download: TomlDownload,
    #[serde(default)]
    pub optional: bool,
    pub desc: Option<String>,
}

#[derive(Deserialize)]
#[serde(try_from = "toml::Table")]
pub(super) enum TomlJar {
    Software(Software),
    Download(TomlDownload),
}

impl Default for TomlJar {
    fn default() -> Self {
        Self::Software(Software::Vanilla)
    }
}

impl TryFrom<toml::Table> for TomlJar {
    type Error = String;

    fn try_from(table: toml::Table) -> Result<Self, Self::Error> {
        let software = match table.clone().try_into() {
            Ok(software) => return Ok(Self::Software(software)),
            Err(error) => error,
        };

        table.try_into().map(Self::Download).map_err(|download| {
            format!(
                "`[jar]` is neither server software ({}) nor a download ({})",
                software.message(),
                download.message()
            )
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Software {
    Vanilla,
    Paper,
    Velocity,
    Waterfall,
    BungeeCord,
    PaperMC {
        project: String,
        build: VersionOrLatest,
    },
    Purpur {
        build: VersionOrLatest,
    },
    Fabric {
        loader: VersionOrLatest,
        installer: VersionOrLatest,
    },
    Quilt {
        loader: VersionOrLatest,
    },
    NeoForge {
        loader: VersionOrLatest,
    },
    Forge {
        loader: VersionOrLatest,
    },
    BuildTools {
        software: Option<String>,
        args: Option<Vec<String>>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum TomlDownload {
    Url(TomlUrl),
    #[serde(alias = "mr")]
    Modrinth(TomlProject),
    #[serde(alias = "cr")]
    CurseRinth(TomlProject),
    #[serde(alias = "cf")]
    CurseForge(TomlProject),
    Spigot(TomlProject),
    Hangar(TomlProject),
    #[serde(rename = "ghrel")]
    GithubRelease(GithubRelease),
    Jenkins(Jenkins),
    Maven(Maven),
}

#[derive(Deserialize)]
pub(super) struct TomlUrl {
    pub url: String,
    pub filename: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct TomlProject {
    pub id: String,
    pub version: VersionOrLatest,
}

#[derive(Deserialize)]
pub(super) struct GithubRelease {
    pub repo: String,
    pub tag: VersionOrLatest,
    pub asset: FilePattern,
}

#[derive(Deserialize)]
pub(super) struct Jenkins {
    pub url: String,
    pub job: String,
    pub build: VersionOrLatest,
    pub artifact: FilePattern,
}

#[derive(Deserialize)]
pub(super) struct Maven {
    pub url: String,
    pub group: String,
    pub artifact: String,
    pub version: VersionOrLatest,
    pub filename: Option<String>,
}

#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct VersionOrLatest(Option<String>);

impl VersionOrLatest {
    pub(super) fn version_and_channel(self) -> (Option<String>, Option<Channel>) {
        let version: Option<String> = self.into();

        match version.as_deref().and_then(Channel::meant_by_version) {
            Some(channel) => (None, Some(channel)),
            None => (version, None),
        }
    }
}

impl From<VersionOrLatest> for Option<String> {
    fn from(VersionOrLatest(written): VersionOrLatest) -> Self {
        written.filter(|version| !version.is_empty() && version != LATEST)
    }
}

#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct FilePattern(Option<String>);

impl From<FilePattern> for Option<String> {
    fn from(FilePattern(written): FilePattern) -> Self {
        let pattern = ["${version}", "${tag}", "${release}"]
            .into_iter()
            .fold(written?, |pattern, placeholder| {
                pattern.replace(placeholder, "*")
            });

        match pattern.as_str() {
            "" | "first" | "any" => None,
            _ if pattern.ends_with(".jar") || pattern.contains('*') => Some(pattern),
            _ => Some(format!("*{pattern}*")),
        }
    }
}
