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
        project_page::curseforge::{icon, page_url, version_name},
    },
};

impl From<CurseForgeMod> for AddonInfo {
    fn from(found: CurseForgeMod) -> Self {
        Self {
            icon: icon(&found).map(str::to_owned),
            page: Url::parse(&page_url(&found)).ok(),
            downloads: Some(found.download_count as u64).filter(|count| *count > 0),
            title: found.name,
            summary: Some(found.summary).filter(|summary| !summary.is_empty()),
            ..Self::default()
        }
    }
}

impl From<CurseForgeFile> for AddonVersionInfo {
    fn from(file: CurseForgeFile) -> Self {
        let channel = match file.release_type {
            1 => Some("release"),
            2 => Some("beta"),
            3 => Some("alpha"),
            _ => None,
        };

        Self {
            name: version_name(&file).to_owned(),
            channel: channel.map(str::to_owned),
            published: Some(file.file_date).filter(|date| !date.is_empty()),
            ..Self::default()
        }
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
    async fn info(&self, ctx: &AppContext) -> Result<AddonInfo> {
        let client = client(ctx)?;
        let found = ctx
            .curseforge_projects
            .project(&client, &self.project)
            .await
            .into_diagnostic()?;
        let project =
            found.ok_or_else(|| miette!("CurseForge has no project `{}`", self.project))?;

        Ok(project.into())
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<AddonVersionInfo>> {
        let Some(file) = file_pinned(self) else {
            return Ok(None);
        };
        let found = client(ctx)?.files_by_id(&[file]).await.into_diagnostic()?;

        Ok(found.into_iter().next().map(AddonVersionInfo::from))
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
