use async_trait::async_trait;
use mcman_api::buildtools::{
    BuildToolsClient, BuildToolsVersion, BUILD_TOOLS_JAR, BUILD_TOOLS_REPOSITORY,
};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{
        buildtools::{BuildToolsAddon, ServerSoftware},
        github::GitHubAddon,
        AddonSource,
    },
    lockfile::{Entry, File},
    package::build::{
        steps::{execute::ExecuteStep, BuildStep},
        PackageBuild,
    },
    platform::{Platform, PlatformKind},
};

use crate::{
    addon::{
        exact, github, written_platform, AddonBuild, ResolveAddon, ResolveContext, ResolvedAddon,
    },
    error::ProviderError,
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

        let (_, jar) = github::resolve_download(context, &build_tools_release()?).await?;
        let output = vec![File::at(server_jar(self.software, &version)?)];
        let resolved = AddonSource::BuildTools(Self {
            software: self.software,
            version: Some(version),
            build: Some(build),
        });
        let mut resolved = ResolvedAddon::new(resolved, output);
        resolved.entry = resolved.entry.with_input_download(&jar);

        Ok(resolved)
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

    fn needed_build(&self, _entry: &Entry) -> Result<Option<AddonBuild>, ProviderError> {
        let (Some(build), Some(version)) = (&self.build, &self.version) else {
            return Ok(None);
        };

        Ok(Some(AddonBuild {
            steps: run_build_tools(self.software, build, version)?,
            launcher_profile: None,
        }))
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

fn build_tools_release() -> Result<GitHubAddon, ProviderError> {
    Ok(GitHubAddon {
        repository: BUILD_TOOLS_REPOSITORY.parse()?,
        tag: None,
        asset: Some(BUILD_TOOLS_JAR.to_owned()),
    })
}

fn server_jar(software: ServerSoftware, version: &str) -> Result<RelativePath, ProviderError> {
    Ok(RelativePath::parse(&format!("{software}-{version}.jar"))?)
}

fn run_build_tools(
    software: ServerSoftware,
    build: &str,
    version: &str,
) -> Result<PackageBuild, ProviderError> {
    let server_jar = server_jar(software, version)?.to_string();
    let mut arguments = vec!["-jar", BUILD_TOOLS_JAR, "--nogui", "--rev", build];
    match software {
        ServerSoftware::Spigot => arguments.extend(["--final-name", &server_jar]),
        // BuildTools ignores --final-name for this jar and names it
        // craftbukkit-<Minecraft version>.jar
        ServerSoftware::CraftBukkit => arguments.extend(["--compile", software.into_str()]),
    }
    let arguments = arguments.into_iter().map(str::to_owned).collect();

    Ok(PackageBuild {
        steps: vec![BuildStep::Execute(ExecuteStep::new("java", arguments))],
    })
}
