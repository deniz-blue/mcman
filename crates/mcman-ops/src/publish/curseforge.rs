use async_trait::async_trait;
use mcman_api::{
    curseforge::MODPACKS_CLASS,
    curseforge_upload::{CurseForgeNewFile, CurseForgeReleaseType, CurseForgeUploadClient},
};
use miette::{bail, Result};

use crate::{
    context::AppContext,
    publish::{
        destination::ReleasePage,
        release::{Channel, Release, ReleaseUpload},
    },
};

pub(crate) struct CurseForgeUpload {
    ctx: AppContext,
    project: u64,
    slug: String,
}

impl CurseForgeUpload {
    pub async fn prepare(ctx: &AppContext, project: u64, release: &Release) -> Result<Self> {
        let Some(core) = ctx.curseforge() else {
            bail!("publishing to CurseForge also needs the API key, to see what the project already has: set `CURSEFORGE_API_KEY`, or `curseforge_api_key` in the config file");
        };
        let Some(found) = core.mod_by_id(project).await? else {
            bail!("CurseForge has no project {project}");
        };
        if found.class_id.is_some_and(|class| class != MODPACKS_CLASS) {
            bail!("`{}` on CurseForge is not a modpack", found.slug);
        }
        let display_name = display_name(release);
        let files = core.latest_files(project, None, None).await?;
        if files
            .iter()
            .any(|file| file.display_name == display_name || file.file_name == release.file_name)
        {
            bail!(
                "CurseForge already has `{display_name}` in `{}`",
                found.slug
            );
        }

        Ok(Self {
            ctx: ctx.clone(),
            project,
            slug: found.slug,
        })
    }

    async fn game_versions(
        &self,
        client: &CurseForgeUploadClient,
        minecraft: &str,
    ) -> Result<Vec<u64>> {
        let of_minecraft: Vec<u64> = client
            .game_version_types()
            .await?
            .into_iter()
            .filter(|kind| kind.slug.starts_with("minecraft"))
            .map(|kind| kind.id)
            .collect();
        let found: Vec<u64> = client
            .game_versions()
            .await?
            .into_iter()
            .filter(|version| version.name == minecraft && of_minecraft.contains(&version.type_id))
            .map(|version| version.id)
            .collect();
        if found.is_empty() {
            bail!("CurseForge does not list Minecraft {minecraft} for uploads");
        }

        Ok(found)
    }
}

fn display_name(release: &Release) -> String {
    format!("{} {}", release.pack_name, release.version)
}

#[async_trait]
impl ReleaseUpload for CurseForgeUpload {
    fn note(&self) -> Option<String> {
        Some("CurseForge reviews a new file before it shows.".to_owned())
    }

    async fn send(&self, release: &Release) -> Result<String> {
        let page = ReleasePage::CurseForge {
            project: self.project,
        };
        let token = page.require_token(&self.ctx.credentials)?;
        let client = CurseForgeUploadClient::with_base_url(
            self.ctx.publishing_http.clone(),
            &self.ctx.api_urls.curseforge_upload,
            token,
        );
        let file = CurseForgeNewFile {
            display_name: display_name(release),
            changelog: release.changelog.clone(),
            release_type: match release.channel {
                Channel::Release => CurseForgeReleaseType::Release,
                Channel::Beta => CurseForgeReleaseType::Beta,
                Channel::Alpha => CurseForgeReleaseType::Alpha,
            },
            game_versions: self.game_versions(&client, &release.minecraft).await?,
        };
        let id = client
            .upload_file(
                self.project,
                &file,
                release.file_name.clone(),
                release.contents().await?,
                release.size,
            )
            .await?;

        Ok(format!(
            "https://www.curseforge.com/minecraft/modpacks/{}/files/{id}",
            self.slug
        ))
    }
}
