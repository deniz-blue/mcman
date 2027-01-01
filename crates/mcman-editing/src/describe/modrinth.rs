use async_trait::async_trait;
use mcman_api::modrinth::{ModrinthProject, ModrinthProjectId, ModrinthVersion, ModrinthVersionId};
use mcman_edit::ReleaseFile;
use mcman_model::{addons::modrinth::ModrinthAddon, version::exact_version};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    describe::DescribeAddon,
    project_page::modrinth::support,
    providers::{PublishedProject, PublishedRelease},
    releases::compatible_versions,
};
use mcman_resolve::context::AppContext;

impl From<ModrinthProject> for PublishedProject {
    fn from(project: ModrinthProject) -> Self {
        Self {
            page: ModrinthAddon::new(&project.slug, None).page(),
            title: project.title,
            summary: project.description,
            icon: project.icon_url.filter(|url| !url.is_empty()),
            downloads: project.downloads,
            client: support(project.client_side),
            server: support(project.server_side),
            ..Self::default()
        }
    }
}

impl From<ModrinthVersion> for PublishedRelease {
    fn from(version: ModrinthVersion) -> Self {
        Self {
            page: ModrinthAddon::new(&version.project_id.0, Some(version.id.0.clone()))
                .version_page(),
            file: ReleaseFile {
                version_id: version.id.0,
                version_number: version.version_number,
                ..ReleaseFile::default()
            },
            channel: version.version_type.try_into().unwrap_or_default(),
            date: version.date_published.chars().take(10).collect(),
            changelog: version.changelog.unwrap_or_default(),
            ..Self::default()
        }
    }
}

async fn version_pinned(
    ctx: &AppContext,
    addon: &ModrinthAddon,
    pin: &str,
) -> Result<Option<ModrinthVersion>> {
    let id = ModrinthVersionId(pin.to_owned());
    if let Some(found) = ctx.modrinth().version(&id).await.into_diagnostic()? {
        return Ok(Some(found));
    }
    let written = addon.loader.as_deref();
    let versions = compatible_versions(ctx, &addon.id, written, Vec::new(), None).await?;
    let mut numbered = versions
        .into_iter()
        .filter(|version| version.version_number == pin);
    let only = numbered.next().filter(|_| numbered.next().is_none());

    Ok(only)
}

#[async_trait]
impl DescribeAddon for ModrinthAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let id = ModrinthProjectId(self.id.clone());
        let found = ctx
            .modrinth_projects
            .project(&ctx.modrinth(), &id)
            .await
            .into_diagnostic()?;
        let project = found.ok_or_else(|| miette!("Modrinth has no project `{}`", self.id))?;

        Ok(project.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let Some(pin) = exact_version(self.version.as_deref()) else {
            return Ok(None);
        };
        let found = version_pinned(ctx, self, pin).await?;

        Ok(found.map(PublishedRelease::from))
    }
}

pub(super) async fn cache_projects(ctx: &AppContext, addons: &[&ModrinthAddon]) -> Result<()> {
    let ids: Vec<ModrinthProjectId> = addons
        .iter()
        .map(|addon| ModrinthProjectId(addon.id.clone()))
        .collect();

    ctx.modrinth_projects
        .projects(&ctx.modrinth(), &ids)
        .await
        .map(drop)
        .into_diagnostic()
}
