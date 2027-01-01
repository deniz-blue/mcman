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
    target::ResolvedTarget,
};
use mcman_types::Side;
use miette::{IntoDiagnostic, Result};

use crate::{context::AppContext, modrinth_versions::identify_files};

#[derive(Clone)]
pub struct AddonDownload<'a> {
    pub addon: &'a AddonSource,
    pub download: DownloadAddon,
}

#[derive(Clone, Debug)]
pub enum IdentifiedFile {
    Modrinth {
        project: Box<ModrinthProject>,
        version: String,
    },
    CurseForge {
        /// Unknown without an API key. The numbers are in the lockfile either way.
        project: Option<Box<CurseForgeMod>>,
        project_id: u64,
        file: u64,
    },
}

#[derive(Default)]
pub struct IdentifiedFiles {
    by_url: HashMap<String, IdentifiedFile>,
}

impl<'a> AddonDownload<'a> {
    pub fn all_in(target: &'a ResolvedTarget) -> impl Iterator<Item = AddonDownload<'a>> {
        target.entries_on(Side::Both).flat_map(|entry| {
            let outputs = entry.contents.output.iter().enumerate();

            outputs.filter_map(|(index, file)| {
                Some(Self {
                    addon: entry.addon_of(index)?,
                    download: file.download()?,
                })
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
    pub fn title(&self) -> Option<&str> {
        match self {
            Self::Modrinth { project, .. } => Some(&project.title),
            Self::CurseForge { project, .. } => project.as_ref().map(|it| it.name.as_str()),
        }
    }

    pub fn page(&self) -> String {
        match self {
            Self::Modrinth { project, .. } => {
                format!("https://modrinth.com/project/{}", project.slug)
            }
            Self::CurseForge { project_id, .. } => {
                format!("https://www.curseforge.com/projects/{project_id}")
            }
        }
    }

    pub fn exact_addon(&self) -> AddonSource {
        match self {
            Self::Modrinth { project, version } => AddonSource::Modrinth(ModrinthAddon::new(
                project.id.to_string(),
                Some(version.clone()),
            )),
            Self::CurseForge {
                project_id, file, ..
            } => AddonSource::CurseForge(CurseForgeAddon {
                project: project_id.to_string(),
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
        let numbered: Vec<NumberedFile<'_>> = files.iter().filter_map(NumberedFile::of).collect();
        if numbered.is_empty() {
            return Ok(());
        }
        let client = ctx.curseforge();
        if let Some(client) = &client {
            let files_by_project = numbered
                .iter()
                .map(|found| (found.addon.project.clone(), Some(found.file)))
                .collect();
            ctx.curseforge_projects
                .cache_projects(client, files_by_project)
                .await
                .into_diagnostic()?;
        }

        for NumberedFile {
            url,
            addon,
            project_id,
            file,
        } in numbered
        {
            let project = match &client {
                Some(client) => ctx
                    .curseforge_projects
                    .project(client, &addon.project)
                    .await
                    .into_diagnostic()?,
                None => None,
            };
            let found = IdentifiedFile::CurseForge {
                project: project.map(Box::new),
                project_id,
                file,
            };
            self.by_url.insert(url.to_owned(), found);
        }

        Ok(())
    }
}

struct NumberedFile<'a> {
    url: &'a str,
    addon: &'a CurseForgeAddon,
    project_id: u64,
    file: u64,
}

impl<'a> NumberedFile<'a> {
    fn of(listed: &'a AddonDownload<'_>) -> Option<Self> {
        let addon = listed.curseforge_addon()?;

        Some(Self {
            url: &listed.download.url,
            addon,
            project_id: addon.project_number()?,
            file: addon.file_number()?,
        })
    }
}

struct ExactModrinthFile<'a> {
    download: &'a DownloadAddon,
    addon: ModrinthAddon,
}

async fn exact_modrinth_files<'a>(
    ctx: &AppContext,
    files: &'a [AddonDownload<'_>],
) -> Result<Vec<ExactModrinthFile<'a>>> {
    let sha512_of = |download: &DownloadAddon| {
        let sha512 = download.checksum(ChecksumAlgorithm::Sha512);
        sha512.map(str::to_owned)
    };
    let from_url = |download: &DownloadAddon| ModrinthAddon::of_file_url(&download.url);
    let unnamed: Vec<String> = files
        .iter()
        .filter(|file| file.modrinth_addon().is_some() && from_url(&file.download).is_none())
        .filter_map(|file| sha512_of(&file.download))
        .collect();
    let by_hash = identify_files(ctx, &unnamed).await?;

    Ok(files
        .iter()
        .filter_map(|file| {
            let declared = file.modrinth_addon()?;
            let addon = from_url(&file.download)
                .or_else(|| by_hash.get(&sha512_of(&file.download)?).cloned())
                .unwrap_or_else(|| declared.clone());

            Some(ExactModrinthFile {
                download: &file.download,
                addon,
            })
        })
        .collect())
}
