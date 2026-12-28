use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{
    curseforge::CurseForgeAddon, download::DownloadAddon, github::GitHubAddon, hangar::HangarAddon,
    jenkins::JenkinsAddon, maven::MavenAddon, modrinth::ModrinthAddon, spigot::SpigotAddon,
    AddonMeta, AddonSource, OptionalInstall,
};
use mcman_types::Side;
use miette::{miette, IntoDiagnostic, Report, Result};

use super::format::{ClientSideMod, Download, GithubRelease, Jenkins, Maven, Project, Url};
use crate::project::ManifestEntry;

impl Download {
    pub fn into_entry(self, directory: &str, side: Side) -> Result<ManifestEntry> {
        Ok(ManifestEntry {
            directory: RelativePath::parse(directory).into_diagnostic()?,
            side,
            meta: AddonMeta::default(),
            source: self.try_into()?,
        })
    }
}

impl TryFrom<ClientSideMod> for ManifestEntry {
    type Error = Report;

    fn try_from(client_mod: ClientSideMod) -> Result<Self> {
        let mut entry = client_mod.download.into_entry("mods", Side::Client)?;
        entry.meta.optional = client_mod.optional.then(|| OptionalInstall {
            on_by_default: false,
            description: client_mod.desc.filter(|text| !text.is_empty()),
        });

        Ok(entry)
    }
}

impl TryFrom<Download> for AddonSource {
    type Error = Report;

    fn try_from(download: Download) -> Result<Self> {
        Ok(match download {
            Download::Url(url) => Self::Download(url.try_into()?),
            Download::Modrinth(project) => Self::Modrinth(project.into()),
            Download::CurseRinth(project) | Download::CurseForge(project) => {
                Self::CurseForge(project.into())
            }
            Download::Spigot(project) => Self::Spigot(project.into()),
            Download::Hangar(project) => Self::Hangar(project.into()),
            Download::GithubRelease(release) => Self::GitHub(release.into()),
            Download::Jenkins(job) => Self::Jenkins(job.into()),
            Download::Maven(artifact) => Self::Maven(artifact.into()),
        })
    }
}

impl TryFrom<Url> for DownloadAddon {
    type Error = Report;

    fn try_from(Url { url, filename }: Url) -> Result<Self> {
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

impl From<Project> for ModrinthAddon {
    fn from(project: Project) -> Self {
        Self {
            id: project.id,
            version: project.version.into(),
            loader: None,
            files: Vec::new(),
        }
    }
}

impl From<Project> for CurseForgeAddon {
    fn from(project: Project) -> Self {
        Self {
            project: project.id,
            version: project.version.into(),
        }
    }
}

impl From<Project> for SpigotAddon {
    fn from(project: Project) -> Self {
        Self {
            resource: project.id,
            version: project.version.into(),
        }
    }
}

impl From<Project> for HangarAddon {
    fn from(project: Project) -> Self {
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
