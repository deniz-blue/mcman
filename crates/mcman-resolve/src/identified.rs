use std::collections::HashMap;

use mcman_api::{
    curseforge::CurseForgeMod,
    modrinth::{ModrinthProject, ModrinthProjectId},
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::{
    addons::{
        curseforge::CurseForgeAddon, download::DownloadAddon, modrinth::ModrinthAddon, AddonSource,
    },
    lockfile::LockedTarget,
};
use mcman_types::Side;
use miette::{IntoDiagnostic, Result};

use crate::{context::AppContext, error::ProviderError, modrinth_versions::identify_files};

#[derive(Clone, Copy)]
pub struct AddonDownload<'a> {
    pub addon: &'a AddonSource,
    pub download: &'a DownloadAddon,
}

#[derive(Clone, Debug)]
pub enum IdentifiedFile {
    Modrinth {
        project: Box<ModrinthProject>,
        version: String,
    },
    CurseForge {
        project: Box<CurseForgeMod>,
        file: u64,
    },
}

#[derive(Default)]
pub struct IdentifiedFiles {
    by_url: HashMap<String, IdentifiedFile>,
}

impl<'a> AddonDownload<'a> {
    pub fn all_in(target: &'a LockedTarget) -> impl Iterator<Item = AddonDownload<'a>> {
        target.package_entries(Side::Both).filter_map(|entry| {
            Some(Self {
                addon: entry.addon?,
                download: entry.package.downloads().next()?,
            })
        })
    }

    fn modrinth_addon(&self) -> Option<&'a ModrinthAddon> {
        if let AddonSource::Modrinth(addon) = self.addon {
            Some(addon)
        } else {
            None
        }
    }

    fn curseforge_addon(&self) -> Option<&'a CurseForgeAddon> {
        if let AddonSource::CurseForge(addon) = self.addon {
            Some(addon)
        } else {
            None
        }
    }
}

impl IdentifiedFile {
    pub fn title(&self) -> &str {
        match self {
            Self::Modrinth { project, .. } => &project.title,
            Self::CurseForge { project, .. } => &project.name,
        }
    }

    pub fn page(&self) -> String {
        match self {
            Self::Modrinth { project, .. } => {
                format!("https://modrinth.com/project/{}", project.slug)
            }
            Self::CurseForge { project, .. } => {
                format!("https://www.curseforge.com/projects/{}", project.id)
            }
        }
    }

    pub fn exact_addon(&self) -> AddonSource {
        match self {
            Self::Modrinth { project, version } => AddonSource::Modrinth(ModrinthAddon::new(
                project.id.to_string(),
                Some(version.clone()),
            )),
            Self::CurseForge { project, file } => AddonSource::CurseForge(CurseForgeAddon {
                project: project.id.to_string(),
                version: Some(file.to_string()),
                channel: None,
            }),
        }
    }
}

impl IdentifiedFiles {
    pub async fn find(ctx: &AppContext, files: &[AddonDownload<'_>]) -> Result<Self> {
        let mut found = Self::default();
        found.add_from_modrinth(ctx, files).await?;
        found.add_from_curseforge(ctx, files).await?;

        Ok(found)
    }

    pub fn of(&self, download: &DownloadAddon) -> Option<&IdentifiedFile> {
        self.by_url.get(&download.url)
    }

    async fn add_from_modrinth(
        &mut self,
        ctx: &AppContext,
        files: &[AddonDownload<'_>],
    ) -> Result<()> {
        let exact = exact_modrinth_files(ctx, files).await?;
        if exact.is_empty() {
            return Ok(());
        }
        let ids: Vec<ModrinthProjectId> = exact
            .iter()
            .map(|file| ModrinthProjectId(file.addon.id.clone()))
            .collect();
        let projects = ctx
            .modrinth_projects
            .projects(&ctx.modrinth(), &ids)
            .await
            .into_diagnostic()?;

        for ExactModrinthFile { download, addon } in exact {
            let project = projects
                .iter()
                .find(|project| project.id.0 == addon.id || project.slug == addon.id);
            if let (Some(project), Some(version)) = (project, addon.version) {
                let found = IdentifiedFile::Modrinth {
                    project: Box::new(project.clone()),
                    version,
                };
                self.by_url.insert(download.url.clone(), found);
            }
        }

        Ok(())
    }

    async fn add_from_curseforge(
        &mut self,
        ctx: &AppContext,
        files: &[AddonDownload<'_>],
    ) -> Result<()> {
        let Some(first) = files.iter().find_map(AddonDownload::curseforge_addon) else {
            return Ok(());
        };
        let client = ctx
            .curseforge()
            .ok_or_else(|| ProviderError::NoCurseForgeKey {
                name: first.project.clone(),
            })?;
        let files_by_project = files
            .iter()
            .filter_map(AddonDownload::curseforge_addon)
            .map(|addon| (addon.project.clone(), addon.file_number()))
            .collect();
        ctx.curseforge_projects
            .cache_projects(&client, files_by_project)
            .await
            .into_diagnostic()?;

        for file in files {
            let Some(addon) = file.curseforge_addon() else {
                continue;
            };
            let project = ctx
                .curseforge_projects
                .project(&client, &addon.project)
                .await
                .into_diagnostic()?;
            if let (Some(project), Some(number)) = (project, addon.file_number()) {
                let found = IdentifiedFile::CurseForge {
                    project: Box::new(project),
                    file: number,
                };
                self.by_url.insert(file.download.url.clone(), found);
            }
        }

        Ok(())
    }
}

struct ExactModrinthFile<'a> {
    download: &'a DownloadAddon,
    addon: ModrinthAddon,
}

async fn exact_modrinth_files<'a>(
    ctx: &AppContext,
    files: &[AddonDownload<'a>],
) -> Result<Vec<ExactModrinthFile<'a>>> {
    let sha512_of = |download: &DownloadAddon| {
        let sha512 = download.checksum(ChecksumAlgorithm::Sha512);
        sha512.map(str::to_owned)
    };
    let from_url = |download: &DownloadAddon| ModrinthAddon::of_file_url(&download.url);
    let unnamed: Vec<String> = files
        .iter()
        .filter(|file| file.modrinth_addon().is_some() && from_url(file.download).is_none())
        .filter_map(|file| sha512_of(file.download))
        .collect();
    let by_hash = identify_files(ctx, &unnamed).await?;

    Ok(files
        .iter()
        .filter_map(|file| {
            let declared = file.modrinth_addon()?;
            let addon = from_url(file.download)
                .or_else(|| by_hash.get(&sha512_of(file.download)?).cloned())
                .unwrap_or_else(|| declared.clone());

            Some(ExactModrinthFile {
                download: file.download,
                addon,
            })
        })
        .collect())
}
