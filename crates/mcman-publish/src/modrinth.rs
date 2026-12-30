use async_trait::async_trait;
use mcman_api::modrinth::{
    ModrinthClient, ModrinthNewVersion, ModrinthProject, ModrinthProjectId, ModrinthProjectType,
    ModrinthVersionQuery,
};
use miette::{bail, Result};

use crate::release::{PackRelease, ReleaseUpload};
use mcman_resolve::{addon::modrinth::version_type_of, context::AppContext};

pub(crate) struct ModrinthUpload {
    ctx: AppContext,
    project: ModrinthProject,
}

fn client(ctx: &AppContext, token: Option<String>) -> ModrinthClient {
    ModrinthClient::with_base_url(ctx.publishing_http.clone(), &ctx.api_urls.modrinth)
        .with_token(token)
}

impl ModrinthUpload {
    pub async fn prepare(ctx: &AppContext, slug: &str, release: &PackRelease) -> Result<Self> {
        let client = client(ctx, ctx.credentials.modrinth_token.clone());
        let Some(project) = client.project(&ModrinthProjectId(slug.to_owned())).await? else {
            bail!("Modrinth has no project `{slug}`, or the token cannot see it");
        };
        if let Some(kind) = project
            .project_type
            .as_ref()
            .filter(|kind| **kind != ModrinthProjectType::Modpack && !project.versions.is_empty())
        {
            bail!("`{slug}` on Modrinth is a {kind}, not a modpack");
        }
        let versions = client
            .versions(&project.id, &ModrinthVersionQuery::default())
            .await?
            .unwrap_or_default();
        if versions
            .iter()
            .any(|version| version.version_number == release.version)
        {
            bail!(
                "Modrinth already has version `{}` of `{slug}`",
                release.version
            );
        }

        Ok(Self {
            ctx: ctx.clone(),
            project,
        })
    }
}

#[async_trait]
impl ReleaseUpload for ModrinthUpload {
    async fn send(&self, release: &PackRelease, token: &str) -> Result<String> {
        let version = ModrinthNewVersion {
            project_id: self.project.id.clone(),
            name: format!("{} {}", release.pack_name, release.version),
            version_number: release.version.clone(),
            changelog: release.changelog.clone(),
            version_type: version_type_of(release.channel),
            game_versions: vec![release.minecraft.clone()],
            loaders: if release.loaders.is_empty() {
                vec!["minecraft".to_owned()]
            } else {
                release.loaders.clone()
            },
        };
        let created = client(&self.ctx, Some(token.to_owned()))
            .create_version(
                &version,
                release.file_name.clone(),
                release.contents().await?,
                release.size,
            )
            .await?;

        Ok(format!(
            "https://modrinth.com/modpack/{}/version/{}",
            self.project.slug, created.id
        ))
    }
}
