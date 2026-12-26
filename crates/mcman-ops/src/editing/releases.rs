use mcman_api::modrinth::{
    ModrinthProjectId, ModrinthVersion, ModrinthVersionQuery, ModrinthVersionType,
};
use mcman_edit::Release;
use mcman_model::addons::version_request::VersionRequest;
use miette::{IntoDiagnostic, Result};

use crate::{context::AppContext, resolve::addon::modrinth::select_version};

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
        sha1: file.hashes.sha1.clone(),
        size: Some(file.size),
    })
}

pub(super) async fn compatible_versions(
    ctx: &AppContext,
    project: &str,
    loaders: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let client = ctx.modrinth();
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

    Ok(versions.iter().filter_map(dated_release).collect())
}

pub async fn release_taken(
    ctx: &AppContext,
    project: &str,
    loaders: Vec<String>,
    minecraft: Option<&str>,
    written: Option<&str>,
) -> Result<Option<DatedRelease>> {
    let versions = compatible_versions(ctx, project, loaders, minecraft).await?;

    Ok(select_version(&versions, VersionRequest::of(written)).and_then(dated_release))
}

pub(super) fn dated_release(version: &ModrinthVersion) -> Option<DatedRelease> {
    Some(DatedRelease {
        release: release_of(version)?,
        date: version.date_published.chars().take(10).collect(),
        channel: match version.version_type {
            ModrinthVersionType::Release => "release",
            ModrinthVersionType::Beta => "beta",
            _ => "alpha",
        },
    })
}
