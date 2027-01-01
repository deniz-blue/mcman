use async_trait::async_trait;
use mcman_api::jenkins::{JenkinsClient, LAST_SUCCESSFUL_BUILD};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, jenkins::JenkinsAddon, AddonSource},
    package::ResolvedPackage,
    platform::Platform,
    version::LATEST,
};

use crate::{
    addon::{loader_names, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for JenkinsAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let (resolved, download) = resolve_download(context, self).await?;
        let resolved = AddonSource::Jenkins(resolved);

        Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        loader_names(platforms).collect()
    }
}

pub async fn resolve_download(
    context: &ResolveContext<'_>,
    addon: &JenkinsAddon,
) -> Result<(JenkinsAddon, DownloadAddon), ProviderError> {
    let selector = build_selector(addon.build.as_deref());
    let build = JenkinsClient::new(context.app.cached_http.clone(), &addon.url)
        .build(&addon.job, selector)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "Jenkins build",
            name: format!("{}/{selector}", addon.job),
        })?;
    let artifact = context.select_build(
        &build.artifacts,
        |artifact| &artifact.file_name,
        addon.artifact.as_deref(),
        "artifact",
    )?;

    let request = DownloadAddon {
        url: build.artifact_url(artifact),
        path: RelativePath::parse(&artifact.file_name)?,
        checksums: None,
        size: None,
    };
    let download = context.pin_download(&request).await?;

    let resolved = JenkinsAddon {
        build: Some(build.number.to_string()),
        artifact: Some(artifact.file_name.clone()),
        ..addon.clone()
    };

    Ok((resolved, download))
}

fn build_selector(build: Option<&str>) -> &str {
    match build {
        None | Some(LATEST) => LAST_SUCCESSFUL_BUILD,
        Some(number) => number,
    }
}
