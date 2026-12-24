use mcman_api::spigot::{SpigotClient, SpigotVersion, BUILD_TOOLS_JAR, BUILD_TOOLS_JOB};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{jenkins::JenkinsAddon, spigot::SpigotAddon},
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
    addon: &SpigotAddon,
    platforms: &[Platform],
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<SpigotAddon>, ProviderError> {
    let client = SpigotClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.spigot);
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
    let package = build_tools_package(build_tools, &build, &version)?;

    let resolved = SpigotAddon {
        version: Some(version),
        build: Some(build),
    };

    Ok(Resolved::new(resolved, package))
}

fn declared_by_platform<'p>(addon: &SpigotAddon, platforms: &'p [Platform]) -> Option<&'p str> {
    if addon.version.is_some() {
        return None;
    }

    platforms.iter().find_map(|platform| match platform {
        Platform::Spigot(spigot) => exact(&spigot.build),
        _ => None,
    })
}

async fn build_for_version(
    client: &SpigotClient,
    minecraft: &str,
) -> Result<String, ProviderError> {
    let found: Option<SpigotVersion> = client.version(minecraft).await?;
    let found = found.ok_or_else(|| ProviderError::NoMatchingVersion {
        requested: minecraft.to_owned(),
    })?;

    Ok(found.build)
}

fn build_tools_job(client: &SpigotClient) -> JenkinsAddon {
    JenkinsAddon {
        url: client.build_tools_jenkins_url(),
        job: BUILD_TOOLS_JOB.to_owned(),
        build: None,
        artifact: Some(BUILD_TOOLS_JAR.to_owned()),
    }
}

fn build_tools_package(
    build_tools: Download,
    build: &str,
    version: &str,
) -> Result<ResolvedPackage, ProviderError> {
    let server_jar = format!("spigot-{version}.jar");
    let arguments = [
        "-jar",
        BUILD_TOOLS_JAR,
        "--nogui",
        "--rev",
        build,
        "--final-name",
        &server_jar,
    ];

    Ok(ResolvedPackage {
        inputs: vec![PinnedInput::Download(build_tools)],
        recipe: BuildRecipe {
            build: Some(PackageBuild {
                steps: vec![BuildStep::Execute(ExecuteStep::new(
                    "java",
                    arguments.map(str::to_owned).to_vec(),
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
