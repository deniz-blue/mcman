use async_trait::async_trait;
use mcman_api::modrinth::{
    ModrinthProject, ModrinthProjectId, ModrinthSideSupport, ModrinthVersion, ModrinthVersionId,
    ModrinthVersionType,
};
use mcman_model::addons::modrinth::ModrinthAddon;
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon, Support},
        releases::compatible_versions,
        Link,
    },
};

fn page_of(project: &str, version: Option<&str>) -> Option<Url> {
    Link::Modrinth {
        project: project.to_owned(),
        version: version.map(str::to_owned),
    }
    .page()
}

fn support(side: ModrinthSideSupport) -> Option<Support> {
    match side {
        ModrinthSideSupport::Required => Some(Support::Required),
        ModrinthSideSupport::Optional => Some(Support::Optional),
        ModrinthSideSupport::Unsupported => Some(Support::Unsupported),
        ModrinthSideSupport::Unknown => None,
    }
}

impl AddonInfo for ModrinthProject {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn summary(&self) -> Option<&str> {
        Some(self.description.as_str()).filter(|summary| !summary.is_empty())
    }

    fn icon(&self) -> Option<&str> {
        self.icon_url.as_deref().filter(|url| !url.is_empty())
    }

    fn downloads(&self) -> Option<u64> {
        self.downloads
    }

    fn page(&self) -> Option<Url> {
        page_of(&self.slug, None)
    }

    fn client(&self) -> Option<Support> {
        support(self.client_side)
    }

    fn server(&self) -> Option<Support> {
        support(self.server_side)
    }
}

impl AddonVersionInfo for ModrinthVersion {
    fn name(&self) -> String {
        self.version_number.clone()
    }

    fn channel(&self) -> Option<&str> {
        match self.version_type {
            ModrinthVersionType::Release => Some("release"),
            ModrinthVersionType::Beta => Some("beta"),
            ModrinthVersionType::Alpha => Some("alpha"),
            ModrinthVersionType::Unknown => None,
        }
    }

    fn published(&self) -> Option<&str> {
        Some(&self.date_published)
    }

    fn changelog(&self) -> Option<&str> {
        self.changelog.as_deref().filter(|text| !text.is_empty())
    }

    fn page(&self) -> Option<Url> {
        page_of(&self.project_id.0, Some(&self.id.0))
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
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        let id = ModrinthProjectId(self.id.clone());
        let found = ctx
            .modrinth_projects
            .project(&ctx.modrinth(), &id)
            .await
            .into_diagnostic()?;
        let project = found.ok_or_else(|| miette!("Modrinth has no project `{}`", self.id))?;

        Ok(Box::new(project))
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let Some(pin) = self.version_request().exact() else {
            return Ok(None);
        };
        let found = version_pinned(ctx, self, pin).await?;

        Ok(found.map(|version| Box::new(version) as Box<dyn AddonVersionInfo>))
    }

    fn offline_page(&self) -> Option<Url> {
        page_of(&self.id, None)
    }

    fn offline_version_page(&self) -> Option<Url> {
        page_of(&self.id, Some(self.version_request().exact()?))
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
