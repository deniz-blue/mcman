use glob::Pattern;
use mcman_api::jenkins::{JenkinsArtifact, JenkinsClient, LAST_SUCCESSFUL_BUILD};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, jenkins::JenkinsAddon},
    package::{source::download::Download, ResolvedPackage},
    satisfies::LATEST,
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{FetchedThisRun, ProviderError, Resolved},
};

pub async fn resolve_download(
    ctx: &AppContext,
    addon: &JenkinsAddon,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<(JenkinsAddon, Download), ProviderError> {
    let selector = build_selector(addon.build.as_deref());
    let build = JenkinsClient::new(ctx.cached_http.clone(), &addon.url)
        .build(&addon.job, selector)
        .await?
        .ok_or_else(|| ProviderError::NotFound {
            kind: "Jenkins build",
            name: format!("{}/{selector}", addon.job),
        })?;
    let artifact = select_artifact(&build.artifacts, addon.artifact.as_deref())?;

    let request = DownloadAddon {
        url: build.artifact_url(artifact),
        path: RelativePath::parse(&artifact.file_name)?,
        checksums: None,
        size: None,
    };
    let download = this_run.pin_download(ctx, &request, parent).await?;

    let resolved = JenkinsAddon {
        build: Some(build.number.to_string()),
        artifact: Some(artifact.file_name.clone()),
        ..addon.clone()
    };

    Ok((resolved, download))
}

pub async fn resolve(
    ctx: &AppContext,
    addon: &JenkinsAddon,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<JenkinsAddon>, ProviderError> {
    let (resolved, download) = resolve_download(ctx, addon, this_run, parent).await?;

    Ok(Resolved::new(resolved, ResolvedPackage::from(download)))
}

fn build_selector(build: Option<&str>) -> &str {
    match build {
        None | Some(LATEST) => LAST_SUCCESSFUL_BUILD,
        Some(number) => number,
    }
}

pub fn select_artifact<'a>(
    artifacts: &'a [JenkinsArtifact],
    requested: Option<&str>,
) -> Result<&'a JenkinsArtifact, ProviderError> {
    let pattern = requested
        .map(|requested| {
            Pattern::new(requested).map_err(|source| ProviderError::InvalidPattern {
                pattern: requested.to_owned(),
                source,
            })
        })
        .transpose()?;

    let matching: Vec<&JenkinsArtifact> = artifacts
        .iter()
        .filter(|artifact| {
            pattern
                .as_ref()
                .is_none_or(|pattern| pattern.matches(&artifact.file_name))
        })
        .collect();

    match matching.as_slice() {
        [artifact] => Ok(artifact),
        [] => Err(ProviderError::NoSuchFile {
            file: requested.unwrap_or("*").to_owned(),
        }),
        several => Err(ProviderError::AmbiguousFile {
            files: several
                .iter()
                .map(|artifact| artifact.file_name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        }),
    }
}
