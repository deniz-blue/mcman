use reqwest_middleware::ClientWithMiddleware;
use serde::{Deserialize, Serialize};

use crate::{service::Service, ApiError};

pub const LAST_SUCCESSFUL_BUILD: &str = "lastSuccessfulBuild";
const BUILD_TREE_QUERY: &str = "number,url,artifacts[fileName,relativePath]";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JenkinsBuild {
    pub number: u64,
    pub url: String,
    pub artifacts: Vec<JenkinsArtifact>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JenkinsArtifact {
    pub file_name: String,
    pub relative_path: String,
}

impl JenkinsBuild {
    pub fn artifact_url(&self, artifact: &JenkinsArtifact) -> String {
        format!(
            "{}/artifact/{}",
            self.url.trim_end_matches('/'),
            artifact.relative_path
        )
    }
}

pub struct JenkinsClient {
    service: Service,
}

impl JenkinsClient {
    pub fn new(http: ClientWithMiddleware, url: impl Into<String>) -> Self {
        Self {
            service: Service::new(http, url.into().trim_end_matches('/')),
        }
    }

    /// `job` may name a job inside folders as `folder/job`. `build` is a build number or a
    /// permalink such as [`LAST_SUCCESSFUL_BUILD`].
    pub async fn build(&self, job: &str, build: &str) -> Result<Option<JenkinsBuild>, ApiError> {
        self.service
            .get(format!("{}/{build}/api/json", job_path(job)))
            .query(&[("tree", BUILD_TREE_QUERY)])
            .json_if_found()
            .await
    }
}

fn job_path(job: &str) -> String {
    job.split('/')
        .map(|part| format!("job/{part}"))
        .collect::<Vec<_>>()
        .join("/")
}
