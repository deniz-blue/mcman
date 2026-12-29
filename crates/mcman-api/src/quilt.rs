use serde::{Deserialize, Serialize};

use crate::ApiError;

pub const QUILT_META: &str = "https://meta.quiltmc.org";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuiltLoaderVersion {
    pub version: String,
}

impl QuiltLoaderVersion {
    /// Quilt marks pre-releases only by a `-` suffix in the version.
    pub fn is_stable(&self) -> bool {
        !self.version.contains('-')
    }
}

client_of!(QuiltMetaClient, QUILT_META);

impl QuiltMetaClient {
    /// Latest first.
    pub async fn loader_versions(&self) -> Result<Vec<QuiltLoaderVersion>, ApiError> {
        self.service.get("v3/versions/loader").json().await
    }
}
