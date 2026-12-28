use async_trait::async_trait;
use mcman_api::modrinth::{
    ModrinthClient, ModrinthNewVersion, ModrinthProject, ModrinthProjectId, ModrinthVersionQuery,
    ModrinthVersionType,
};
use miette::{bail, Result};

use crate::{
    context::{AppContext, Credentials},
    publish::{
        destination::ReleasePage,
        release::{Channel, Release, ReleaseUpload},
    },
};

pub(crate) struct ModrinthUpload {
    client: ModrinthClient,
    project: ModrinthProject,
    page: ReleasePage,
    credentials: Credentials,
}

impl ModrinthUpload {
    pub async fn prepare(ctx: &AppContext, slug: &str, release: &Release) -> Result<Self> {
        let client =
            ModrinthClient::with_base_url(ctx.publishing_http.clone(), &ctx.api_urls.modrinth)
                .with_token(ctx.credentials.modrinth_token.clone());
        let Some(project) = client.project(&ModrinthProjectId(slug.to_owned())).await? else {
            bail!("Modrinth has no project `{slug}`, or the token cannot see it");
        };
        if let Some(kind) = project
            .project_type
            .as_deref()
            .filter(|kind| *kind != "modpack" && !project.versions.is_empty())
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
            client,
            project,
            page: ReleasePage::Modrinth {
                project: slug.to_owned(),
            },
            credentials: ctx.credentials.clone(),
        })
    }
}

#[async_trait]
impl ReleaseUpload for ModrinthUpload {
    async fn send(&self, release: &Release) -> Result<String> {
        self.page.require_token(&self.credentials)?;
        let version = ModrinthNewVersion {
            project_id: self.project.id.clone(),
            name: format!("{} {}", release.pack_name, release.version),
            version_number: release.version.clone(),
            changelog: release.changelog.clone(),
            version_type: match release.channel {
                Channel::Release => ModrinthVersionType::Release,
                Channel::Beta => ModrinthVersionType::Beta,
                Channel::Alpha => ModrinthVersionType::Alpha,
            },
            game_versions: vec![release.minecraft.clone()],
            loaders: match release.loaders.is_empty() {
                true => vec!["minecraft".to_owned()],
                false => release.loaders.clone(),
            },
        };
        let created = self
            .client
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
