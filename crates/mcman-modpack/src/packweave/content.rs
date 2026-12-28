use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_types::Side;
use serde::{Deserialize, Serialize};

use crate::packweave::pack::CONTENT_FOLDER;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackweaveContentType {
    Mod,
    Resourcepack,
    Shader,
    Datapack,
}

impl PackweaveContentType {
    pub const ALL: [Self; 4] = [Self::Mod, Self::Resourcepack, Self::Shader, Self::Datapack];

    pub fn folder_in_pack(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::Resourcepack => "resourcepacks",
            Self::Shader => "shaders",
            Self::Datapack => "datapacks",
        }
    }

    pub fn folder_in_game(self) -> &'static str {
        match self {
            Self::Shader => "shaderpacks",
            other => other.folder_in_pack(),
        }
    }

    pub fn of_content_file(path: &str) -> Option<Self> {
        let inside = path.strip_prefix(CONTENT_FOLDER)?.strip_prefix('/')?;
        let (folder, file) = inside.rsplit_once('/')?;
        if !file.ends_with(".json") {
            return None;
        }

        Self::ALL
            .into_iter()
            .find(|kind| folder == kind.folder_in_pack())
    }

    pub fn of_installed_file(path: &RelativePath) -> Option<Self> {
        let folder = path.parent()?;

        Self::ALL
            .into_iter()
            .find(|kind| folder.as_path().as_os_str() == kind.folder_in_game())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackweaveProvider {
    #[default]
    Modrinth,
    Curseforge,
    Url,
    Local,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackweaveSide {
    #[default]
    Auto,
    Both,
    Client,
    Server,
}

impl From<Side> for PackweaveSide {
    fn from(side: Side) -> Self {
        match side {
            Side::Client => Self::Client,
            Side::Server => Self::Server,
            Side::Both => Self::Auto,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackweaveSupport {
    #[default]
    Required,
    Optional,
    Unsupported,
    #[serde(untagged)]
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackweaveContent {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub side: PackweaveSide,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub preferred: PackweaveProvider,
    #[serde(default)]
    pub sources: BTreeMap<PackweaveProvider, PackweaveSource>,
    #[serde(default)]
    pub dependents: Vec<String>,
    #[serde(default)]
    pub client_side: PackweaveSupport,
    #[serde(default)]
    pub server_side: PackweaveSupport,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackweaveSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub filename: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub download_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha512: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_size: Option<u64>,
}

impl PackweaveContent {
    pub fn added_by_author(
        name: String,
        side: Side,
        provider: PackweaveProvider,
        source: PackweaveSource,
    ) -> Self {
        let support_unless = |excluded: Side| {
            if side == excluded {
                PackweaveSupport::Unsupported
            } else {
                PackweaveSupport::Required
            }
        };

        Self {
            name,
            side: side.into(),
            explicit: true,
            disabled: false,
            preferred: provider,
            sources: BTreeMap::from([(provider, source)]),
            dependents: Vec::new(),
            client_side: support_unless(Side::Server),
            server_side: support_unless(Side::Client),
        }
    }

    pub fn runs_on(&self) -> Side {
        match self.side {
            PackweaveSide::Client => Side::Client,
            PackweaveSide::Server => Side::Server,
            PackweaveSide::Both => Side::Both,
            PackweaveSide::Auto => {
                match (
                    self.client_side == PackweaveSupport::Unsupported,
                    self.server_side == PackweaveSupport::Unsupported,
                ) {
                    (false, true) => Side::Client,
                    (true, false) => Side::Server,
                    _ => Side::Both,
                }
            }
        }
    }

    pub fn preferred_source(&self) -> Option<&PackweaveSource> {
        self.sources.get(&self.preferred)
    }

    pub fn file_name_in_pack(&self) -> String {
        let slug = self
            .preferred_source()
            .map(|source| source.slug.as_str())
            .filter(|slug| !slug.is_empty())
            .unwrap_or(&self.name);
        let safe: String = slug
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'a'..='z' | '0'..='9' | '-' | '_' => c,
                _ => '-',
            })
            .collect();

        if safe.is_empty() {
            "item".to_owned()
        } else {
            safe
        }
    }
}
