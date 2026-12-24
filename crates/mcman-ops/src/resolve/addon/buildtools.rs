use mcman_api::buildtools::{
    BuildToolsClient, BuildToolsVersion, BUILD_TOOLS_JAR, BUILD_TOOLS_JOB,
};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{
        buildtools::{BuildToolsAddon, ServerSoftware},
        jenkins::JenkinsAddon,
    },
    package::{
        artifact::PackageArtifact,
        build::{
            steps::{execute::ExecuteStep, BuildStep},
            PackageBuild,
        },
        recipe::BuildRecipe,
        source::{download::Download, PinnedInput},
        ResolvedPackage,
    },
    platform::{minecraft::MinecraftPlatform, Platform},
};
use mcman_output::TaskHandle;

use crate::{
    context::AppContext,
    resolve::{
        addon::{exact, jenkins},
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &BuildToolsAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<BuildToolsAddon>, ProviderError> {
    let client = BuildToolsClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.buildtools);
    let version = addon
        .version
        .clone()
        .or_else(|| MinecraftPlatform::version_in(platforms).map(str::to_owned))
        .ok_or(ProviderError::PlatformRequired)?;

    let declared = addon
        .build
        .as_deref()
        .or_else(|| declared_by_platform(addon, platforms));
    let build = match declared {
        Some(build) => build.to_owned(),
        None => build_for_version(&client, &version).await?,
    };

    let (_, build_tools) = jenkins::resolve_download(
        ctx,
        &build_tools_job(&client),
        &RelativePath::root(),
        this_run,
        parent,
    )
    .await?;
    let package = build_tools_package(build_tools, addon.software, &build, &version)?;

    let resolved = BuildToolsAddon {
        software: addon.software,
        version: Some(version),
        build: Some(build),
    };

    Ok(Resolved::new(resolved, package))
}

fn declared_by_platform<'p>(addon: &BuildToolsAddon, platforms: &'p [Platform]) -> Option<&'p str> {
    if addon.version.is_some() {
        return None;
    }

    platforms.iter().find_map(|platform| match platform {
        Platform::Spigot(spigot) => exact(&spigot.build),
        _ => None,
    })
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
    build_tools: Download,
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
        ServerSoftware::CraftBukkit => arguments.extend(["--compile", software.name()]),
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
