use crate::{
    addons::{jenkins::JenkinsAddon, spigot::SpigotAddon},
    api::spigot::{SpigotClient, SpigotVersion, BUILD_TOOLS_JAR, BUILD_TOOLS_JOB},
    context::AppContext,
    core::relative_path::RelativePath,
    output::TaskHandle,
    package::{
        artifact::PackageArtifact,
        build::{
            steps::{execute::ExecuteStep, BuildStep},
            PackageBuild,
        },
        recipe::BuildRecipe,
        source::{download::Download, PackageSource},
        BuiltPackage, Package,
    },
    platform::{minecraft::MinecraftPlatform, Platform},
    resolve::{
        addon::{jenkins::Jenkins, AddonResolver},
        satisfies::{is_none_or_eq, unless_latest},
        ProviderError, Resolved, Satisfies,
    },
};

pub struct Spigot {
    client: SpigotClient,
    jenkins: Jenkins,
}

impl Spigot {
    pub fn new(ctx: &AppContext) -> Self {
        Self {
            jenkins: Jenkins::new(ctx),
            client: SpigotClient::new(ctx.cached_http.clone()),
        }
    }

    async fn build_for_version(&self, minecraft: &str) -> Result<String, ProviderError> {
        let found: Option<SpigotVersion> = self.client.version(minecraft).await?;
        let found = found.ok_or_else(|| ProviderError::NoMatchingVersion {
            requested: minecraft.to_owned(),
        })?;

        Ok(found.build)
    }

    fn build_tools_job(&self) -> JenkinsAddon {
        JenkinsAddon {
            url: self.client.build_tools_jenkins_url(),
            job: BUILD_TOOLS_JOB.to_owned(),
            build: None,
            artifact: Some(BUILD_TOOLS_JAR.to_owned()),
        }
    }
}

impl AddonResolver for Spigot {
    type Addon = SpigotAddon;

    async fn resolve(
        &self,
        addon: &SpigotAddon,
        platforms: &[Platform],
        parent: &TaskHandle,
    ) -> Result<Resolved<SpigotAddon>, ProviderError> {
        let version = addon
            .version
            .clone()
            .or_else(|| MinecraftPlatform::version_in(platforms).map(str::to_owned))
            .ok_or(ProviderError::PlatformRequired)?;

        let build = match &addon.build {
            Some(build) => build.clone(),
            None => self.build_for_version(&version).await?,
        };

        let (_, build_tools) = self
            .jenkins
            .resolve_download(&self.build_tools_job(), parent)
            .await?;
        let package = build_tools_package(build_tools, &build, &version)?;

        let resolved = SpigotAddon {
            version: Some(version),
            build: Some(build),
        };

        Ok(Resolved::new(resolved, package))
    }
}

impl Satisfies for SpigotAddon {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.version), self.version.as_ref())
            && is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

fn build_tools_package(
    build_tools: Download,
    build: &str,
    version: &str,
) -> Result<Package, ProviderError> {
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

    Ok(Package::Built(BuiltPackage {
        sources: vec![PackageSource::Download(build_tools)],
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
    }))
}
