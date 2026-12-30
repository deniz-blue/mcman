use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, download::DownloadAddon, github::GitHubAddon, hangar::HangarAddon,
    jenkins::JenkinsAddon, maven::MavenAddon, modrinth::ModrinthAddon, spigot::SpigotAddon,
    AddonSource, OptionalInstall,
};
use mcman_types::Side;
use miette::{miette, IntoDiagnostic, Report, Result};

use super::format::{
    Addons, ClientSideMod, GithubRelease, Jenkins, Maven, TomlDownload, TomlProject, TomlUrl, World,
};
use crate::project::placed::PlacedAddon;

impl Addons {
    pub fn into_entries(self) -> Result<Vec<PlacedAddon>> {
        let mods = self.mods.into_iter();
        let mods = mods.map(|download| download.into_entry("mods", Side::Both));
        let clientside = self.clientsidemods.into_iter().map(PlacedAddon::try_from);
        let plugins = self.plugins.into_iter();
        let plugins = plugins.map(|download| download.into_entry("plugins", Side::Both));
        let datapacks = self
            .worlds
            .into_iter()
            .flat_map(|(name, world)| world.into_datapack_entries(&name));

        mods.chain(clientside)
            .chain(plugins)
            .chain(datapacks)
            .collect()
    }
}

impl World {
    fn into_datapack_entries(self, name: &str) -> impl Iterator<Item = Result<PlacedAddon>> {
        let directory = format!("{name}/datapacks");

        self.datapacks
            .into_iter()
            .map(move |datapack| datapack.into_entry(&directory, Side::Both))
    }
}

impl TomlDownload {
    pub fn into_entry(self, directory: &str, side: Side) -> Result<PlacedAddon> {
        let directory = RelativePath::parse(directory).into_diagnostic()?;

        Ok(PlacedAddon::new(directory, side, self.try_into()?))
    }
}

impl TryFrom<ClientSideMod> for PlacedAddon {
    type Error = Report;

    fn try_from(client_mod: ClientSideMod) -> Result<Self> {
        let mut entry = client_mod.download.into_entry("mods", Side::Client)?;
        entry.addon.meta.optional = client_mod.optional.then(|| OptionalInstall {
            on_by_default: false,
            description: client_mod.desc.filter(|text| !text.is_empty()),
        });

        Ok(entry)
    }
}

impl TryFrom<TomlDownload> for AddonSource {
    type Error = Report;

    fn try_from(download: TomlDownload) -> Result<Self> {
        Ok(match download {
            TomlDownload::Url(url) => Self::Download(url.try_into()?),
            TomlDownload::Modrinth(project) => Self::Modrinth(project.into()),
            TomlDownload::CurseRinth(project) | TomlDownload::CurseForge(project) => {
                Self::CurseForge(project.into())
            }
            TomlDownload::Spigot(project) => Self::Spigot(project.into()),
            TomlDownload::Hangar(project) => Self::Hangar(project.into()),
            TomlDownload::GithubRelease(release) => Self::GitHub(release.into()),
            TomlDownload::Jenkins(job) => Self::Jenkins(job.into()),
            TomlDownload::Maven(artifact) => Self::Maven(artifact.into()),
        })
    }
}

impl TryFrom<TomlUrl> for DownloadAddon {
    type Error = Report;

    fn try_from(TomlUrl { url, filename }: TomlUrl) -> Result<Self> {
        let path = match filename {
            Some(name) => RelativePath::parse(&name).into_diagnostic()?,
            None => Self::file_name_of(&url)
                .ok_or_else(|| miette!("`{url}` does not end in a file name"))?,
        };

        Ok(Self {
            url,
            path,
            checksums: None,
            size: None,
        })
    }
}

impl From<TomlProject> for ModrinthAddon {
    fn from(project: TomlProject) -> Self {
        let (version, channel) = project.version.version_and_channel();

        Self {
            id: project.id,
            version,
            channel,
            loader: None,
            files: Vec::new(),
        }
    }
}

impl From<TomlProject> for CurseForgeAddon {
    fn from(project: TomlProject) -> Self {
        let (version, channel) = project.version.version_and_channel();

        Self {
            project: project.id,
            version,
            channel,
        }
    }
}

impl From<TomlProject> for SpigotAddon {
    fn from(project: TomlProject) -> Self {
        Self {
            resource: project.id,
            version: project.version.into(),
        }
    }
}

impl From<TomlProject> for HangarAddon {
    fn from(project: TomlProject) -> Self {
        let slug = project.id.rsplit('/').next().unwrap_or_default();

        Self {
            project: slug.to_owned(),
            version: project.version.into(),
        }
    }
}

impl From<GithubRelease> for GitHubAddon {
    fn from(release: GithubRelease) -> Self {
        Self {
            repository: release.repo,
            tag: release.tag.into(),
            asset: release.asset.into(),
        }
    }
}

impl From<Jenkins> for JenkinsAddon {
    fn from(jenkins: Jenkins) -> Self {
        Self {
            url: jenkins.url,
            job: jenkins.job,
            build: jenkins.build.into(),
            artifact: jenkins.artifact.into(),
        }
    }
}

impl From<Maven> for MavenAddon {
    fn from(maven: Maven) -> Self {
        Self {
            classifier: maven.classifier(),
            group: maven.group,
            artifact: maven.artifact,
            repository: Some(maven.url),
            version: maven.version.into(),
            extension: None,
        }
    }
}

impl Maven {
    pub fn classifier(&self) -> Option<String> {
        let name = self.filename.as_deref()?;
        let rest = name.strip_prefix("${artifact}-${version}-")?;

        Some(rest.trim_end_matches(".jar").to_owned())
    }
}
