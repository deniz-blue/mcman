use std::{collections::BTreeMap, io, path::PathBuf};

use miette::Diagnostic;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zip::result::ZipError;

use crate::{
    maven::{MavenCoordinate, MavenCoordinateError},
    mojang::{MojangArguments, MojangLibraryArtifact, MojangRule, MojangVersionType},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeoForgeInstallProfile {
    pub spec: u32,
    pub profile: String,
    pub version: String,
    pub minecraft: String,
    pub json: String,
    pub server_jar_path: Option<String>,
    #[serde(default)]
    pub data: BTreeMap<String, NeoForgeSidedData>,
    #[serde(default)]
    pub processors: Vec<NeoForgeProcessor>,
    #[serde(default)]
    pub libraries: Vec<NeoForgeLibrary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NeoForgeSidedData {
    pub client: NeoForgeDataValue,
    pub server: NeoForgeDataValue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum NeoForgeDataValue {
    MavenArtifact(MavenCoordinate),
    InstallerFile(String),
    Literal(String),
}

impl TryFrom<String> for NeoForgeDataValue {
    type Error = MavenCoordinateError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if let Some(coordinate) = text
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            return coordinate.parse().map(Self::MavenArtifact);
        }

        if let Some(literal) = text
            .strip_prefix('\'')
            .and_then(|text| text.strip_suffix('\''))
        {
            return Ok(Self::Literal(literal.to_owned()));
        }

        match text.starts_with('/') {
            true => Ok(Self::InstallerFile(text)),
            false => Ok(Self::Literal(text)),
        }
    }
}

impl From<NeoForgeDataValue> for String {
    fn from(value: NeoForgeDataValue) -> Self {
        match value {
            NeoForgeDataValue::MavenArtifact(coordinate) => format!("[{coordinate}]"),
            NeoForgeDataValue::InstallerFile(path) => path,
            NeoForgeDataValue::Literal(text) => format!("'{text}'"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NeoForgeSide {
    Client,
    Server,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NeoForgeProcessor {
    pub sides: Option<Vec<NeoForgeSide>>,
    pub jar: MavenCoordinate,
    #[serde(default)]
    pub classpath: Vec<MavenCoordinate>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub outputs: BTreeMap<String, String>,
}

impl NeoForgeProcessor {
    pub fn runs_on(&self, side: NeoForgeSide) -> bool {
        self.sides
            .as_ref()
            .is_none_or(|sides| sides.contains(&side))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeoForgeVersionJson {
    pub id: String,
    pub inherits_from: String,
    pub main_class: String,
    #[serde(rename = "type")]
    pub kind: MojangVersionType,
    pub time: String,
    pub release_time: String,
    pub arguments: MojangArguments,
    pub libraries: Vec<NeoForgeLibrary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NeoForgeLibrary {
    pub name: MavenCoordinate,
    pub downloads: NeoForgeLibraryDownloads,
    #[serde(default)]
    pub rules: Vec<MojangRule>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NeoForgeLibraryDownloads {
    pub artifact: MojangLibraryArtifact,
}

#[derive(Clone, Debug)]
pub struct NeoForgeInstaller {
    pub profile: NeoForgeInstallProfile,
    pub version: NeoForgeVersionJson,
}

#[derive(Debug, Error, Diagnostic)]
pub enum NeoForgeInstallerError {
    #[error("could not read the installer `{}`", .path.display())]
    #[diagnostic(code(mcman::neoforge_installer_open))]
    Open {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("`{}` is not a zip archive", .path.display())]
    #[diagnostic(code(mcman::neoforge_installer_zip))]
    Zip {
        path: PathBuf,
        #[source]
        source: ZipError,
    },

    #[error("the installer `{}` has no `{entry}`", .path.display())]
    #[diagnostic(code(mcman::neoforge_installer_entry))]
    MissingEntry { path: PathBuf, entry: String },

    #[error("`{entry}` in the installer `{}` is not the expected JSON", .path.display())]
    #[diagnostic(code(mcman::neoforge_installer_json))]
    Json {
        path: PathBuf,
        entry: String,
        #[source]
        source: serde_json::Error,
    },
}
