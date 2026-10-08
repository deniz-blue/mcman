use std::sync::Arc;

use glob::Pattern;
use reqwest_middleware::ClientWithMiddleware;

use crate::{
    addons::{download::DownloadAddon, jenkins::JenkinsAddon},
    api::jenkins::{JenkinsArtifact, JenkinsBuild, JenkinsClient, LAST_SUCCESSFUL_BUILD},
    context::AppContext,
    core::relative_path::RelativePath,
    output::TaskHandle,
    package::{source::download::Download, Package},
    platform::Platform,
    resolve::{
        addon::AddonResolver,
        pin::pin_download,
        satisfies::{is_none_or_eq, unless_latest},
        ProviderError, Resolved, Satisfies, LATEST,
    },
    store::Store,
};

pub struct Jenkins {
    api_http: ClientWithMiddleware,
    download_http: ClientWithMiddleware,
    store: Arc<Store>,
}

impl Jenkins {
    pub fn new(ctx: &AppContext) -> Self {
        Self {
            api_http: ctx.cached_http.clone(),
            download_http: ctx.http.clone(),
            store: ctx.store.clone(),
        }
    }
}

impl Jenkins {
    pub async fn resolve_download(
        &self,
        addon: &JenkinsAddon,
        parent: &TaskHandle,
    ) -> Result<(JenkinsAddon, Download), ProviderError> {
        let selector = build_selector(addon.build.as_deref());
        let build = JenkinsClient::new(self.api_http.clone(), &addon.url)
            .build::<JenkinsBuild>(&addon.job, selector, Some(JenkinsBuild::TREE_QUERY))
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
        let download = pin_download(&self.download_http, &self.store, &request, parent).await?;

        let resolved = JenkinsAddon {
            build: Some(build.number.to_string()),
            artifact: Some(artifact.file_name.clone()),
            ..addon.clone()
        };

        Ok((resolved, download))
    }
}

impl AddonResolver for Jenkins {
    type Addon = JenkinsAddon;

    async fn resolve(
        &self,
        addon: &JenkinsAddon,
        _platforms: &[Platform],
        parent: &TaskHandle,
    ) -> Result<Resolved<JenkinsAddon>, ProviderError> {
        let (resolved, download) = self.resolve_download(addon, parent).await?;

        Ok(Resolved::new(resolved, Package::from(download)))
    }
}

impl Satisfies for JenkinsAddon {
    fn satisfies(&self, request: &Self) -> bool {
        let artifact_matches = request.artifact.as_deref().is_none_or(|pattern| {
            self.artifact
                .as_deref()
                .is_some_and(|name| Pattern::new(pattern).is_ok_and(|glob| glob.matches(name)))
        });

        self.url == request.url
            && self.job == request.job
            && is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
            && artifact_matches
    }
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
