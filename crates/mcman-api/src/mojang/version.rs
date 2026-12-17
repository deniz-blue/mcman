use std::collections::BTreeMap;

use mcman_io::checksum::{ChecksumAlgorithm, Checksums, ChecksumsError};
use serde::{Deserialize, Serialize};
use serde_with::{serde_as, OneOrMany};

use crate::mojang::{
    rules::{rules_allow, MojangEnvironment, MojangRule},
    MojangVersionType,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MojangVersionDetails {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: MojangVersionType,
    pub main_class: String,
    pub java_version: Option<MojangJavaVersion>,
    pub downloads: MojangVersionDownloads,
    pub libraries: Vec<MojangLibrary>,
    pub asset_index: MojangAssetIndex,
    pub assets: String,
    pub arguments: Option<MojangArguments>,
    pub minecraft_arguments: Option<String>,
    pub minimum_launcher_version: Option<u32>,
    pub time: String,
    pub release_time: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MojangJavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangVersionDownloads {
    pub client: MojangDownload,
    pub client_mappings: Option<MojangDownload>,
    pub server: Option<MojangDownload>,
    pub server_mappings: Option<MojangDownload>,
    pub windows_server: Option<MojangDownload>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MojangDownload {
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

impl MojangDownload {
    pub fn checksums(&self) -> Result<Checksums, ChecksumsError> {
        Checksums::new(ChecksumAlgorithm::Sha1, self.sha1.clone())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MojangAssetIndex {
    pub id: String,
    pub total_size: u64,
    #[serde(flatten)]
    pub download: MojangDownload,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangLibrary {
    pub name: String,
    pub downloads: Option<MojangLibraryDownloads>,
    pub url: Option<String>,
    #[serde(default)]
    pub rules: Vec<MojangRule>,
    #[serde(default)]
    pub natives: BTreeMap<String, String>,
    pub extract: Option<MojangLibraryExtract>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangLibraryDownloads {
    pub artifact: Option<MojangLibraryArtifact>,
    #[serde(default)]
    pub classifiers: BTreeMap<String, MojangLibraryArtifact>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MojangLibraryArtifact {
    pub path: String,
    #[serde(flatten)]
    pub download: MojangDownload,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangLibraryExtract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

impl MojangLibrary {
    pub fn is_allowed(&self, environment: &MojangEnvironment) -> bool {
        rules_allow(&self.rules, environment)
    }

    pub fn native_classifier(&self, environment: &MojangEnvironment) -> Option<String> {
        let template = self.natives.get(environment.os.name())?;

        Some(template.replace("${arch}", environment.arch_bits()))
    }

    pub fn native_artifact(
        &self,
        environment: &MojangEnvironment,
    ) -> Option<&MojangLibraryArtifact> {
        let classifier = self.native_classifier(environment)?;

        self.downloads.as_ref()?.classifiers.get(&classifier)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MojangArguments {
    #[serde(default)]
    pub game: Vec<MojangArgument>,
    #[serde(default)]
    pub jvm: Vec<MojangArgument>,
}

#[serde_as]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MojangArgument {
    Plain(String),
    Conditional {
        rules: Vec<MojangRule>,
        #[serde_as(as = "OneOrMany<_>")]
        value: Vec<String>,
    },
}

impl MojangArgument {
    pub fn values(&self, environment: &MojangEnvironment) -> &[String] {
        match self {
            Self::Plain(value) => std::slice::from_ref(value),
            Self::Conditional { rules, value } if rules_allow(rules, environment) => value,
            Self::Conditional { .. } => &[],
        }
    }
}
