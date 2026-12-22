use mcman_api::modrinth::{
    ModrinthClient, ModrinthProjectId, ModrinthVersion, ModrinthVersionQuery,
};
use mcman_edit::Release;
use miette::{IntoDiagnostic, Result};

use crate::context::AppContext;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatedRelease {
    pub release: Release,
    pub date: String,
    pub channel: &'static str,
}

pub(super) fn release_of(version: &ModrinthVersion) -> Option<Release> {
    let file = version.primary_file()?;

    Some(Release {
        version_id: version.id.0.clone(),
        version_number: version.version_number.clone(),
        file_name: file.filename.clone(),
        url: file.url.clone(),
        sha512: file.hashes.sha512.clone(),
    })
}

pub(super) async fn compatible_versions(
    ctx: &AppContext,
    project: &str,
    loaders: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let client = ModrinthClient::new(ctx.cached_http.clone());
    let query = ModrinthVersionQuery {
        loaders,
        game_versions: minecraft.map(str::to_owned).into_iter().collect(),
        featured: None,
    };
    let versions = client
        .versions(&ModrinthProjectId(project.to_owned()), &query)
        .await
        .into_diagnostic()?;

    Ok(versions.unwrap_or_default())
}

pub async fn releases_of(
    ctx: &AppContext,
    project: &str,
    loaders: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<DatedRelease>> {
    let versions = compatible_versions(ctx, project, loaders, minecraft).await?;

    Ok(versions
        .iter()
        .filter_map(|version| {
            Some(DatedRelease {
                release: release_of(version)?,
                date: version.date_published.chars().take(10).collect(),
                channel: match version.version_type {
                    mcman_api::modrinth::ModrinthVersionType::Release => "release",
                    mcman_api::modrinth::ModrinthVersionType::Beta => "beta",
                    _ => "alpha",
                },
            })
        })
        .collect())
}
