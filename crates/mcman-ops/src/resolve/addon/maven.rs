use mcman_api::maven::{MavenClient, MavenCoordinate};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, maven::MavenAddon},
    package::ResolvedPackage,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{addon::exact, FetchedThisRun, ProviderError, Resolved},
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &MavenAddon,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<MavenAddon>, ProviderError> {
    let repository = addon
        .repository
        .as_deref()
        .unwrap_or(&ctx.api_urls.maven_central);
    let client = MavenClient::new(ctx.cached_http.clone(), repository);
    let version = match exact(&addon.version) {
        Some(version) => version.to_owned(),
        None => newest_version(&client, &addon.group, &addon.artifact).await?,
    };
    let coordinate = MavenCoordinate {
        group: addon.group.clone(),
        artifact: addon.artifact.clone(),
        version,
        classifier: addon.classifier.clone(),
        extension: addon.extension.clone(),
    };
    let url = match coordinate.version.ends_with("-SNAPSHOT") {
        true => client.snapshot_artifact_url(&coordinate).await?,
        false => client.artifact_url(&coordinate),
    };

    let request = DownloadAddon {
        checksums: client.sha1_of_file(&url).await?,
        url,
        path: RelativePath::parse(&coordinate.file_name())?,
        size: None,
    };
    let download = this_run.pin_download(ctx, &request, parent).await?;
    let resolved = MavenAddon {
        version: Some(coordinate.version),
        ..addon.clone()
    };

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

async fn newest_version(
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
