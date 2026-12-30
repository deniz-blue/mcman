use async_trait::async_trait;
use mcman_api::modrinth::{ModrinthProject, ModrinthProjectId, ModrinthVersion, ModrinthVersionId};
use mcman_model::{addons::modrinth::ModrinthAddon, satisfies::exact_version};
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        link::Link,
        project_page::modrinth::support,
        releases::compatible_versions,
    },
};

fn page_of(project: &str, version: Option<&str>) -> Option<Url> {
    Link::Modrinth {
        project: project.to_owned(),
        version: version.map(str::to_owned),
    }
    .page()
}

impl From<ModrinthProject> for AddonInfo {
    fn from(project: ModrinthProject) -> Self {
        Self {
            page: page_of(&project.slug, None),
            title: project.title,
            summary: Some(project.description).filter(|summary| !summary.is_empty()),
            icon: project.icon_url.filter(|url| !url.is_empty()),
            downloads: project.downloads,
            client: support(project.client_side),
            server: support(project.server_side),
        }
    }
}

impl From<ModrinthVersion> for AddonVersionInfo {
    fn from(version: ModrinthVersion) -> Self {
        Self {
            page: page_of(&version.project_id.0, Some(&version.id.0)),
            name: version.version_number,
            channel: version.version_type.try_into().ok(),
            published: Some(version.date_published),
            changelog: version.changelog.filter(|text| !text.is_empty()),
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
    let loaders = addon.loader.iter().cloned().collect();
    let versions = compatible_versions(ctx, &addon.id, loaders, None).await?;
    let mut numbered = versions
        .into_iter()
        .filter(|version| version.version_number == pin);
    let only = numbered.next().filter(|_| numbered.next().is_none());

    Ok(only)
}

#[async_trait]
impl DescribeAddon for ModrinthAddon {
    async fn info(&self, ctx: &AppContext) -> Result<AddonInfo> {
        let id = ModrinthProjectId(self.id.clone());
        let found = ctx
            .modrinth_projects
            .project(&ctx.modrinth(), &id)
            .await
            .into_diagnostic()?;
        let project = found.ok_or_else(|| miette!("Modrinth has no project `{}`", self.id))?;

        Ok(project.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<AddonVersionInfo>> {
        let Some(pin) = exact_version(self.version.as_deref()) else {
            return Ok(None);
        };
        let found = version_pinned(ctx, self, pin).await?;

        Ok(found.map(AddonVersionInfo::from))
    }

    fn offline_page(&self) -> Option<Url> {
        page_of(&self.id, None)
    }

    fn offline_version_page(&self) -> Option<Url> {
        page_of(&self.id, Some(exact_version(self.version.as_deref())?))
    }

    async fn include_in_next_fetch(&self, ctx: &AppContext) {
        let id = ModrinthProjectId(self.id.clone());

        ctx.modrinth_projects.include_in_next_fetch(vec![id]).await;
    }

    async fn fetch_included(&self, ctx: &AppContext) -> Result<()> {
        let client = ctx.modrinth();

        ctx.modrinth_projects
            .projects(&client, &[])
            .await
            .map(drop)
            .into_diagnostic()
    }
}
