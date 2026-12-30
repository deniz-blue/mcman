use std::path::{Path, PathBuf};

use async_trait::async_trait;
use mcman_api::{curseforge::CurseForgeReleaseType, modrinth::ModrinthVersionType};
use mcman_model::manifest::PackFormat;
use mcman_output::{Amount, Outcome, TaskReporter};
use miette::{bail, IntoDiagnostic, Result, WrapErr};
use reqwest::Body;

use crate::{
    curseforge::CurseForgeUpload, destination::ReleasePage, github::GitHubUpload,
    modrinth::ModrinthUpload,
};
use mcman_ops::{export::loaders::loader_versions, project::targets::BuiltTarget};
use mcman_resolve::context::{AppContext, Credentials};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, strum::Display)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[strum(serialize_all = "lowercase")]
pub enum UploadChannel {
    #[default]
    Release,
    Beta,
    Alpha,
}

impl From<UploadChannel> for ModrinthVersionType {
    fn from(channel: UploadChannel) -> Self {
        match channel {
            UploadChannel::Release => Self::Release,
            UploadChannel::Beta => Self::Beta,
            UploadChannel::Alpha => Self::Alpha,
        }
    }
}

impl From<UploadChannel> for CurseForgeReleaseType {
    fn from(channel: UploadChannel) -> Self {
        match channel {
            UploadChannel::Release => Self::Release,
            UploadChannel::Beta => Self::Beta,
            UploadChannel::Alpha => Self::Alpha,
        }
    }
}

pub struct PackRelease {
    pub pack_name: String,
    pub version: String,
    pub channel: UploadChannel,
    pub changelog: String,
    pub file_name: String,
    pub size: u64,
    file: PathBuf,
    pub minecraft: String,
    pub loaders: Vec<String>,
}

#[async_trait]
pub(crate) trait ReleaseUpload: Send + Sync {
    fn note(&self) -> Option<String> {
        None
    }

    fn writes_changelog(&self) -> bool {
        true
    }

    async fn send(&self, release: &PackRelease, token: &str) -> Result<String>;
}

pub struct PendingRelease {
    pub release: PackRelease,
    pub page: ReleasePage,
    credentials: Credentials,
    upload: Box<dyn ReleaseUpload>,
}

impl PackRelease {
    pub async fn contents(&self) -> Result<Body> {
        let file = tokio::fs::File::open(&self.file)
            .await
            .into_diagnostic()
            .wrap_err_with(|| format!("could not read `{}`", self.file.display()))?;

        Ok(Body::from(file))
    }

    fn of(
        ctx: &AppContext,
        built: &BuiltTarget,
        channel: UploadChannel,
        changelog: String,
    ) -> Result<Self> {
        let Some(version) = built.meta.get("version").cloned() else {
            bail!("publishing needs a version, so declare `meta version=\"…\"`");
        };
        let [pack] = built.files.as_slice() else {
            bail!("`{}` is not a single pack file", built.name);
        };
        let mut loaders = loader_versions(&built.platforms, PackFormat::Mrpack)?;
        let Some(minecraft) = loaders.remove("minecraft") else {
            bail!("publishing needs a Minecraft version, so declare `platform minecraft`");
        };
        let path = pack.path.to_string();
        let extension = Path::new(&path)
            .extension()
            .unwrap_or_default()
            .to_string_lossy();

        Ok(Self {
            pack_name: built.meta.pack_name(&built.name).to_owned(),
            channel,
            changelog,
            file_name: sanitize_filename::sanitize(format!("{}-{version}.{extension}", built.name)),
            size: pack.object.size,
            file: ctx.store.objects().path(&pack.object.key),
            minecraft,
            loaders: loaders
                .into_keys()
                .map(|name| name.trim_end_matches("-loader").to_owned())
                .collect(),
            version,
        })
    }
}

impl PendingRelease {
    pub async fn prepare(
        ctx: &AppContext,
        page: ReleasePage,
        built: BuiltTarget,
        channel: UploadChannel,
        changelog: String,
    ) -> Result<Self> {
        let release = PackRelease::of(ctx, &built, channel, changelog)?;
        let upload: Box<dyn ReleaseUpload> = match &page {
            ReleasePage::Modrinth { project } => {
                Box::new(ModrinthUpload::prepare(ctx, project, &release).await?)
            }
            ReleasePage::CurseForge { project } => {
                Box::new(CurseForgeUpload::prepare(ctx, *project, &release).await?)
            }
            ReleasePage::GitHub { repository } => {
                Box::new(GitHubUpload::prepare(ctx, repository, &release).await?)
            }
        };

        Ok(Self {
            release,
            page,
            credentials: ctx.credentials.clone(),
            upload,
        })
    }

    pub fn note(&self) -> Option<String> {
        self.upload.note()
    }

    pub fn writes_changelog(&self) -> bool {
        self.upload.writes_changelog()
    }

    pub async fn publish(self, reporter: &TaskReporter) -> Result<String> {
        let token = self.page.require_token(&self.credentials)?;
        let parent = reporter.task(format!("Publishing to {}", self.page.site()));
        let task = parent.task(self.release.file_name.clone());
        let address = self.upload.send(&self.release, token).await?;
        task.finish(Outcome::Uploaded, Some(Amount::Bytes(self.release.size)));

        Ok(address)
    }
}
