use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{
        buildtools::{BuildToolsAddon, ServerSoftware},
        download::DownloadAddon,
        fabric::FabricAddon,
        forge::ForgeAddon,
        install::InstallKind,
        jenkins::JenkinsAddon,
        neoforge::NeoForgeAddon,
        papermc::PaperMcAddon,
        AddonSource,
    },
    platform::{Platform, PlatformKind},
};
use miette::{miette, IntoDiagnostic, Result};

use super::format::{Jar, Software, VersionOrLatest};

const BUNGEECORD_JENKINS: &str = "https://ci.md-5.net";
const PURPUR_API: &str = "https://api.purpurmc.org/v2/purpur";

pub(super) struct ServerJar {
    pub platform: Platform,
    pub source: Option<AddonSource>,
}

impl Jar {
    pub fn into_server_jar(self, minecraft: Option<&str>) -> Result<ServerJar> {
        match self {
            Self::Software(software) => software.into_server_jar(minecraft),
            Self::Download(download) => Ok(ServerJar::new(
                PlatformKind::Bukkit,
                None,
                Some(download.try_into()?),
            )),
        }
    }
}

impl Software {
    fn into_server_jar(self, minecraft: Option<&str>) -> Result<ServerJar> {
        use PlatformKind as Kind;

        Ok(match self {
            Self::Vanilla => ServerJar::new(Kind::Minecraft, None, None),
            Self::PaperMC { project, build } => ServerJar::papermc(project, build.into()),
            Self::Paper => ServerJar::papermc("paper".to_owned(), None),
            Self::Velocity => ServerJar::papermc("velocity".to_owned(), None),
            Self::Waterfall => ServerJar::papermc("waterfall".to_owned(), None),
            Self::BungeeCord => ServerJar::bungeecord(),
            Self::Purpur { build } => ServerJar::purpur(minecraft, build)?,
            Self::BuildTools { software, .. } => ServerJar::buildtools(software)?,
            Self::Fabric { loader, installer } => ServerJar::new(
                Kind::Fabric,
                loader.into(),
                Some(AddonSource::Fabric(FabricAddon {
                    install: InstallKind::Server,
                    loader: None,
                    installer: installer.into(),
                })),
            ),
            Self::Quilt { loader } => ServerJar::new(Kind::Quilt, loader.into(), None),
            Self::NeoForge { loader } => ServerJar::new(
                Kind::NeoForge,
                loader.into(),
                Some(AddonSource::NeoForge(NeoForgeAddon {
                    install: InstallKind::Server,
                    version: None,
                })),
            ),
            Self::Forge { loader } => ServerJar::new(
                Kind::Forge,
                loader.into(),
                Some(AddonSource::Forge(ForgeAddon {
                    install: InstallKind::Server,
                    version: None,
                })),
            ),
        })
    }
}

impl ServerJar {
    pub fn new(kind: PlatformKind, version: Option<String>, source: Option<AddonSource>) -> Self {
        Self {
            platform: Platform {
                version,
                ..Platform::unpinned(kind)
            },
            source,
        }
    }

    fn papermc(project: String, build: Option<String>) -> Self {
        let kind = match project.as_str() {
            "velocity" => PlatformKind::Velocity,
            "waterfall" => PlatformKind::BungeeCord,
            "folia" => PlatformKind::Folia,
            _ => PlatformKind::Paper,
        };
        let source = AddonSource::PaperMc(PaperMcAddon {
            project,
            version: None,
            build,
            channel: None,
        });

        Self::new(kind, None, Some(source))
    }

    fn bungeecord() -> Self {
        let source = AddonSource::Jenkins(JenkinsAddon {
            url: BUNGEECORD_JENKINS.to_owned(),
            job: "BungeeCord".to_owned(),
            build: None,
            artifact: Some("BungeeCord.jar".to_owned()),
        });

        Self::new(PlatformKind::BungeeCord, None, Some(source))
    }

    fn purpur(minecraft: Option<&str>, build: VersionOrLatest) -> Result<Self> {
        let minecraft = minecraft.ok_or_else(|| {
            miette!("a Purpur server needs `mc_version` to be a version, not `latest`")
        })?;
        let build = Option::from(build).unwrap_or_else(|| "latest".to_owned());
        let source = AddonSource::Download(DownloadAddon {
            url: format!("{PURPUR_API}/{minecraft}/{build}/download"),
            path: RelativePath::parse("server.jar").into_diagnostic()?,
            checksums: None,
            size: None,
        });

        Ok(Self::new(PlatformKind::Purpur, None, Some(source)))
    }

    fn buildtools(software: Option<String>) -> Result<Self> {
        let software: ServerSoftware = software
            .as_deref()
            .unwrap_or("spigot")
            .parse()
            .into_diagnostic()?;
        let kind = match software {
            ServerSoftware::CraftBukkit => PlatformKind::Bukkit,
            ServerSoftware::Spigot => PlatformKind::Spigot,
        };
        let source = AddonSource::BuildTools(BuildToolsAddon {
            software,
            version: None,
            build: None,
        });

        Ok(Self::new(kind, None, Some(source)))
    }
}
