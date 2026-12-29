use serde::{Deserialize, Serialize};

use crate::ApiError;

pub const SPIGOT_HUB: &str = "https://hub.spigotmc.org";
pub const BUILD_TOOLS_JOB: &str = "BuildTools";
pub const BUILD_TOOLS_JAR: &str = "BuildTools.jar";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuildToolsVersion {
    #[serde(rename = "name")]
    pub build: String,
}

client_of!(BuildToolsClient, SPIGOT_HUB);

impl BuildToolsClient {
    pub async fn version(&self, minecraft: &str) -> Result<Option<BuildToolsVersion>, ApiError> {
        self.service
            .get(format!("versions/{minecraft}.json"))
            .json_if_found()
            .await
    }

    pub fn build_tools_jenkins_url(&self) -> String {
        self.service.url("jenkins")
    }
}
