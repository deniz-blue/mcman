use std::collections::HashMap;

use async_trait::async_trait;
use mcman_api::curseforge::{CurseForgeFile, CurseForgeReleaseType};
use mcman_edit::ReleaseFile;
use mcman_model::{addons::curseforge::CurseForgeAddon, version::exact_version};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    describe::DescribeAddon,
    find::curseforge::client,
    providers::{day_of, ListedChannel, PublishedProject, PublishedRelease},
};
use mcman_resolve::context::AppContext;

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

impl From<CurseForgeFile> for PublishedRelease {
    fn from(file: CurseForgeFile) -> Self {
        Self {
            file: ReleaseFile {
                version_id: file.id.to_string(),
                version_number: file.name().to_owned(),
                ..ReleaseFile::default()
            },
            channel: file.release_type.try_into().ok(),
            date: day_of(&file.file_date),
            ..Self::default()
        }
    }
}

fn file_pinned(addon: &CurseForgeAddon) -> Option<u64> {
    exact_version(addon.version.as_deref())?.parse().ok()
}

#[async_trait]
impl DescribeAddon for CurseForgeAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let client = client(ctx)?;
        let found = ctx
            .curseforge_projects
            .project(&client, &self.project)
            .await
            .into_diagnostic()?;
        let found = found.ok_or_else(|| miette!("CurseForge has no project `{}`", self.project))?;
        let project = PublishedProject::from(found);

        Ok(PublishedProject {
            downloads: project.downloads.filter(|count| *count > 0),
            ..project
        })
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let Some(file) = file_pinned(self) else {
            return Ok(None);
        };
        let mut found = client(ctx)?.files_by_id(&[file]).await.into_diagnostic()?;

        Ok(found.remove(&file).map(PublishedRelease::from))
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
