use mcman_api::{
    curseforge::CurseForgeReleaseType,
    modrinth::{ModrinthProjectId, ModrinthVersion, ModrinthVersionQuery, ModrinthVersionType},
};
use mcman_edit::ReleaseFile;
use mcman_model::addons::version_request::VersionRequest;
use miette::{IntoDiagnostic, Result};

use mcman_resolve::{addon::modrinth::select_version, context::AppContext};

#[derive(Clone, Debug, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "kebab-case")]
pub enum ListedChannel {
    Release,
    Beta,
    Alpha,
    Snapshot,
    PreRelease,
    #[strum(transparent)]
    Named(String),
}

impl ListedChannel {
    pub(super) fn of_hangar(name: &str) -> Self {
        match name {
            "Release" => Self::Release,
            "Beta" => Self::Beta,
            "Alpha" => Self::Alpha,
            "Snapshot" => Self::Snapshot,
            _ => Self::Named(name.to_owned()),
        }
    }
}

impl TryFrom<ModrinthVersionType> for ListedChannel {
    type Error = ModrinthVersionType;

    fn try_from(kind: ModrinthVersionType) -> std::result::Result<Self, Self::Error> {
        match kind {
            ModrinthVersionType::Release => Ok(Self::Release),
            ModrinthVersionType::Beta => Ok(Self::Beta),
            ModrinthVersionType::Alpha => Ok(Self::Alpha),
            ModrinthVersionType::Unknown => Err(kind),
        }
    }
}

impl TryFrom<CurseForgeReleaseType> for ListedChannel {
    type Error = CurseForgeReleaseType;

    fn try_from(kind: CurseForgeReleaseType) -> std::result::Result<Self, Self::Error> {
        match kind {
            CurseForgeReleaseType::Release => Ok(Self::Release),
            CurseForgeReleaseType::Beta => Ok(Self::Beta),
            CurseForgeReleaseType::Alpha => Ok(Self::Alpha),
            CurseForgeReleaseType::Unknown(_) => Err(kind),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatedRelease {
    pub release: ReleaseFile,
    pub date: String,
    pub channel: ListedChannel,
}

pub(super) fn release_of(version: &ModrinthVersion) -> Option<ReleaseFile> {
    let file = version.primary_file()?;

    Some(ReleaseFile {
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
    written_loader: Option<&str>,
    otherwise: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let client = ctx.modrinth();
    let id = ModrinthProjectId(project.to_owned());
    let loaders = ctx
        .modrinth_projects
        .loaders_to_filter_by(&client, &id, written_loader, otherwise)
        .await
        .into_diagnostic()?;
    let query = ModrinthVersionQuery {
        loaders,
        game_versions: minecraft.map(str::to_owned).into_iter().collect(),
        featured: None,
    };
    let versions = client.versions(&id, &query).await.into_diagnostic()?;

    Ok(versions.unwrap_or_default())
}

pub async fn releases_of(
    ctx: &AppContext,
    project: &str,
    written_loader: Option<&str>,
    otherwise: Vec<String>,
    minecraft: Option<&str>,
) -> Result<Vec<DatedRelease>> {
    let versions = compatible_versions(ctx, project, written_loader, otherwise, minecraft).await?;

    Ok(versions.iter().filter_map(dated_release).collect())
}

pub async fn release_taken(
    ctx: &AppContext,
    project: &str,
    written_loader: Option<&str>,
    otherwise: Vec<String>,
    minecraft: Option<&str>,
    request: VersionRequest<'_>,
) -> Result<Option<DatedRelease>> {
    let versions = compatible_versions(ctx, project, written_loader, otherwise, minecraft).await?;

    Ok(select_version(&versions, request).and_then(dated_release))
}

pub(super) fn dated_release(version: &ModrinthVersion) -> Option<DatedRelease> {
    Some(DatedRelease {
        release: release_of(version)?,
        date: version.date_published.chars().take(10).collect(),
        channel: version
            .version_type
            .try_into()
            .unwrap_or(ListedChannel::Alpha),
    })
}
