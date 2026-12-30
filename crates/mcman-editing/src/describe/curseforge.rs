use std::collections::HashMap;

use async_trait::async_trait;
use mcman_api::curseforge::{CurseForgeFile, CurseForgeMod};
use mcman_model::{addons::curseforge::CurseForgeAddon, satisfies::exact_version};
use miette::{miette, IntoDiagnostic, Result};
use url::Url;

use crate::{
    describe::{AddonInfo, AddonVersionInfo, DescribeAddon},
    find::curseforge::client,
};
use mcman_resolve::context::AppContext;

impl From<CurseForgeMod> for AddonInfo {
    fn from(found: CurseForgeMod) -> Self {
        Self {
            icon: found.icon_url().map(str::to_owned),
            page: Url::parse(&found.page_url()).ok(),
            downloads: Some(found.download_count as u64).filter(|count| *count > 0),
            title: found.name,
            summary: Some(found.summary).filter(|summary| !summary.is_empty()),
            ..Self::default()
        }
    }
}

impl From<CurseForgeFile> for AddonVersionInfo {
    fn from(file: CurseForgeFile) -> Self {
        Self {
            name: file.name().to_owned(),
            channel: file.release_type.try_into().ok(),
            published: Some(file.file_date).filter(|date| !date.is_empty()),
            ..Self::default()
        }
    }
}

fn file_pinned(addon: &CurseForgeAddon) -> Option<u64> {
    exact_version(addon.version.as_deref())?.parse().ok()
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
        let mut found = client(ctx)?.files_by_id(&[file]).await.into_diagnostic()?;

        Ok(found.remove(&file).map(AddonVersionInfo::from))
    }
}

pub(super) async fn cache_projects(ctx: &AppContext, addons: &[&CurseForgeAddon]) -> Result<()> {
    let client = client(ctx)?;
    let pinned_files: HashMap<String, Option<u64>> = addons
        .iter()
        .map(|addon| (addon.project.clone(), file_pinned(addon)))
        .collect();

    ctx.curseforge_projects
        .cache_projects(&client, pinned_files)
        .await
        .into_diagnostic()
}
