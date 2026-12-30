use async_trait::async_trait;
use mcman_api::maven::{MavenClient, MavenCoordinate};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, maven::MavenAddon, AddonSource},
    package::ResolvedPackage,
};

use crate::resolve::{
    addon::{exact, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for MavenAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let repository = self.repository.as_deref();
        let repository = repository.unwrap_or(&context.app.api_urls.maven_central);
        let client = MavenClient::new(context.app.cached_http.clone(), repository);
        let version = match exact(&self.version) {
            Some(version) => version.to_owned(),
            None => latest_version(&client, &self.group, &self.artifact).await?,
        };
        let coordinate = MavenCoordinate {
            group: self.group.clone(),
            artifact: self.artifact.clone(),
            version,
            classifier: self.classifier.clone(),
            extension: self.extension.clone(),
        };
        let url = if coordinate.version.ends_with("-SNAPSHOT") {
            client.snapshot_artifact_url(&coordinate).await?
        } else {
            client.artifact_url(&coordinate)
        };

        let request = DownloadAddon {
            checksums: client.sha1_of_file(&url).await?,
            url,
            path: RelativePath::parse(&coordinate.file_name())?,
            size: None,
        };
        let download = context.pin_download(&request).await?;
        let resolved = AddonSource::Maven(Self {
            version: Some(coordinate.version),
            ..self.clone()
        });

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }
}

async fn latest_version(
    client: &MavenClient,
    group: &str,
    artifact: &str,
) -> Result<String, ProviderError> {
    let metadata = client.metadata(group, artifact).await?;

    metadata
        .release
        .or(metadata.latest)
        .or_else(|| metadata.versions.last().cloned())
        .ok_or_else(|| ProviderError::NotFound {
            kind: "version of",
            name: format!("{group}:{artifact}"),
        })
}
