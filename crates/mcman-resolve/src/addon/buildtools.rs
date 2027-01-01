use async_trait::async_trait;
use mcman_api::buildtools::{
    BuildToolsClient, BuildToolsVersion, BUILD_TOOLS_JAR, BUILD_TOOLS_JOB,
};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{
        buildtools::{BuildToolsAddon, ServerSoftware},
        download::DownloadAddon,
        jenkins::JenkinsAddon,
        AddonSource,
    },
    lockfile::Entry,
    package::{
        artifact::PackageArtifact,
        build::{
            steps::{execute::ExecuteStep, BuildStep},
            PackageBuild,
        },
        recipe::BuildRecipe,
        source::PinnedInput,
        ResolvedPackage,
    },
    platform::{Platform, PlatformKind},
};

use crate::{
    addon::{exact, jenkins, written_platform, ResolveAddon, ResolveContext, ResolvedAddon},
    error::ProviderError,
    Resolved,
};

#[async_trait]
impl ResolveAddon for BuildToolsAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let app = context.app;
        let client =
            BuildToolsClient::with_base_url(app.cached_http.clone(), &app.api_urls.buildtools);
        let version = match &self.version {
            Some(version) => version.clone(),
            None => context.minecraft_version()?.to_owned(),
        };
        let declared = self.build.as_deref();
        let build = match declared.or_else(|| declared_by_platform(context, self)) {
            Some(build) => build.to_owned(),
            None => build_for_version(&client, &version).await?,
        };

        let (_, jar) = jenkins::resolve_download(context, &build_tools_job(&client)).await?;
        let package = build_tools_package(jar, self.software, &build, &version)?;
        let resolved = AddonSource::BuildTools(Self {
            software: self.software,
            version: Some(version),
            build: Some(build),
        });

        Ok(Resolved::new(resolved, package))
    }

    fn platforms_asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        if self.version.is_some() {
            return Vec::new();
        }
        let mut asked_about: Vec<Platform> = written_platform(platforms, PlatformKind::Minecraft)
            .into_iter()
            .collect();
        if self.build.is_none() {
            let spigot = written_platform(platforms, PlatformKind::Spigot);
            asked_about.extend(spigot.filter(|spigot| exact(&spigot.build).is_some()));
        }

        asked_about
    }

    fn packages_from_lock(
        &self,
        entry: &Entry,
        _platforms: &[Platform],
    ) -> Option<Vec<ResolvedPackage>> {
        let jar = entry.input_download()?;
        let build = self.build.as_deref()?;
        let version = self.version.as_deref()?;
        let package = build_tools_package(jar, self.software, build, version).ok()?;

        Some(vec![package])
    }
}

fn declared_by_platform<'a>(
    context: &ResolveContext<'a>,
    addon: &BuildToolsAddon,
) -> Option<&'a str> {
    if addon.version.is_some() {
        return None;
    }

    exact(&Platform::of_kind(context.platforms, PlatformKind::Spigot)?.build)
}

async fn build_for_version(
    client: &BuildToolsClient,
    minecraft: &str,
) -> Result<String, ProviderError> {
    let found: Option<BuildToolsVersion> = client.version(minecraft).await?;
    let found = found.ok_or_else(|| ProviderError::NoMatchingVersion {
        requested: minecraft.to_owned(),
    })?;

    Ok(found.build)
}

fn build_tools_job(client: &BuildToolsClient) -> JenkinsAddon {
    JenkinsAddon {
        url: client.build_tools_jenkins_url(),
        job: BUILD_TOOLS_JOB.to_owned(),
        build: None,
        artifact: Some(BUILD_TOOLS_JAR.to_owned()),
    }
}

fn build_tools_package(
    build_tools: DownloadAddon,
    software: ServerSoftware,
    build: &str,
    version: &str,
) -> Result<ResolvedPackage, ProviderError> {
    let server_jar = format!("{software}-{version}.jar");
    let mut arguments = vec!["-jar", BUILD_TOOLS_JAR, "--nogui", "--rev", build];
    match software {
        ServerSoftware::Spigot => arguments.extend(["--final-name", &server_jar]),
        // BuildTools ignores --final-name for this jar and names it
        // craftbukkit-<Minecraft version>.jar
        ServerSoftware::CraftBukkit => arguments.extend(["--compile", software.into_str()]),
    }

    Ok(ResolvedPackage {
        inputs: vec![PinnedInput::Download(build_tools)],
        recipe: BuildRecipe {
            build: Some(PackageBuild {
                steps: vec![BuildStep::Execute(ExecuteStep::new(
                    "java",
                    arguments.into_iter().map(str::to_owned).collect(),
                ))],
            }),
            artifacts: vec![PackageArtifact {
                from: RelativePath::parse(&server_jar)?,
                to: None,
            }],
        },
        ..ResolvedPackage::default()
    })
}
