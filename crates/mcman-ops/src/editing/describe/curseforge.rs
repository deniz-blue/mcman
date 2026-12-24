use async_trait::async_trait;
use mcman_api::curseforge::{CurseForgeFile, CurseForgeMod};
use mcman_model::addons::{curseforge::CurseForgeAddon, version_request::VersionRequest};
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    context::AppContext,
    editing::{
        describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
        find::curseforge::client,
        project_page::curseforge::{icon, page_url},
    },
};

impl AddonInfo for CurseForgeMod {
    fn title(&self) -> String {
        self.name.clone()
    }

    fn summary(&self) -> Option<&str> {
        Some(self.summary.as_str()).filter(|summary| !summary.is_empty())
    }

    fn icon(&self) -> Option<&str> {
        icon(self)
    }

    fn downloads(&self) -> Option<u64> {
        Some(self.download_count as u64).filter(|count| *count > 0)
    }

    fn page(&self) -> Option<Url> {
        Url::parse(&page_url(self)).ok()
    }
}

impl AddonVersionInfo for CurseForgeFile {
    fn name(&self) -> String {
        match self.display_name.is_empty() {
            true => self.file_name.clone(),
            false => self.display_name.clone(),
        }
    }

    fn channel(&self) -> Option<&str> {
        match self.release_type {
            1 => Some("release"),
            2 => Some("beta"),
            3 => Some("alpha"),
            _ => None,
        }
    }

    fn published(&self) -> Option<&str> {
        Some(self.file_date.as_str()).filter(|date| !date.is_empty())
    }
}

fn file_pinned(addon: &CurseForgeAddon) -> Option<u64> {
    VersionRequest::of(addon.version.as_deref())
        .exact()?
        .parse()
        .ok()
}

#[async_trait]
impl DescribeAddon for CurseForgeAddon {
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        let client = client(ctx)?;
        let found = ctx
            .curseforge_projects
            .project(&client, &self.project)
            .await
            .into_diagnostic()?;
        let project =
            found.ok_or_else(|| miette!("CurseForge has no project `{}`", self.project))?;

        Ok(Box::new(project))
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        let Some(file) = file_pinned(self) else {
            return Ok(None);
        };
        let found = client(ctx)?.files_by_id(&[file]).await.into_diagnostic()?;

        Ok(found
            .into_iter()
            .next()
            .map(|file| Box::new(file) as Box<dyn AddonVersionInfo>))
    }

    async fn include_in_next_fetch(&self, ctx: &AppContext) {
        ctx.curseforge_projects
            .include_in_next_fetch(&self.project, file_pinned(self))
            .await;
    }

    async fn fetch_included(&self, ctx: &AppContext) -> Result<()> {
        let client = client(ctx)?;

        ctx.curseforge_projects
            .fetch_included(&client)
            .await
            .into_diagnostic()
    }
}
