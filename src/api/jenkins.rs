use reqwest_middleware::ClientWithMiddleware;
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{get_json_if_found, ApiError};

pub const LAST_SUCCESSFUL_BUILD: &str = "lastSuccessfulBuild";

#[derive(Clone, Debug, Deserialize)]
pub struct JenkinsBuild {
    pub number: u64,
    pub url: String,
    pub artifacts: Vec<JenkinsArtifact>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JenkinsArtifact {
    pub file_name: String,
    pub relative_path: String,
}

impl JenkinsBuild {
    pub const TREE_QUERY: &str = "number,url,artifacts[fileName,relativePath]";

    pub fn artifact_url(&self, artifact: &JenkinsArtifact) -> String {
        format!(
            "{}/artifact/{}",
            self.url.trim_end_matches('/'),
            artifact.relative_path
        )
    }
}

pub struct JenkinsClient {
    http: ClientWithMiddleware,
    url: String,
}

impl JenkinsClient {
    pub fn new(http: ClientWithMiddleware, url: impl Into<String>) -> Self {
        Self {
            http,
            url: url.into(),
        }
    }

    /// `job` may name a job inside folders as `folder/job`. `build` is a build number or a
    /// permalink such as [`LAST_SUCCESSFUL_BUILD`]. `tree` is Jenkins' field filter, e.g.
    /// [`JenkinsBuild::TREE_QUERY`]; without one Jenkins returns every field.
    pub async fn build<T: DeserializeOwned>(
        &self,
        job: &str,
        build: &str,
        tree: Option<&str>,
    ) -> Result<Option<T>, ApiError> {
        let url = format!(
            "{}/{}/{build}/api/json",
            self.url.trim_end_matches('/'),
            job_path(job),
        );
        let query: Vec<_> = tree.map(|tree| ("tree", tree)).into_iter().collect();

        get_json_if_found(&self.http, &url, &query).await
    }
}

fn job_path(job: &str) -> String {
    job.split('/')
        .map(|part| format!("job/{part}"))
        .collect::<Vec<_>>()
        .join("/")
}
