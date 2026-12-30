use std::collections::HashMap;

use mcman_api::curseforge::{CurseForgeClass, CurseForgeMod};
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, AddonSource, PackageMeta},
    package::source::download::Download,
};
use miette::Result;

use mcman_resolve::context::AppContext;

pub(super) struct CurseForgeFiles {
    projects: HashMap<u64, CurseForgeMod>,
}

impl CurseForgeFiles {
    pub async fn fetch(ctx: &AppContext, downloads: &[(Download, PackageMeta)]) -> Result<Self> {
        let ids: Vec<u64> = downloads
            .iter()
            .filter_map(|(download, _)| Some(download.curseforge.as_ref()?.project_id))
            .collect();
        let Some(client) = ctx.curseforge().filter(|_| !ids.is_empty()) else {
            return Ok(Self {
                projects: HashMap::new(),
            });
        };
        let projects = client
            .mods(&ids)
            .await?
            .into_iter()
            .map(|project| (project.id, project))
            .collect();

        Ok(Self { projects })
    }

    pub fn title_of(&self, download: &Download) -> Option<&str> {
        let origin = download.curseforge.as_ref()?;

        Some(&self.projects.get(&origin.project_id)?.name)
    }

    pub fn source_of(&self, download: &Download) -> Option<AddonSource> {
        let origin = download.curseforge.as_ref()?;
        let project = self.projects.get(&origin.project_id)?;
        let is_mod = project.class_id == Some(CurseForgeClass::Mods);

        Some(AddonSource::CurseForge(CurseForgeAddon {
            project: if is_mod {
                project.slug.clone()
            } else {
                project.id.to_string()
            },
            version: Some(origin.file_id.to_string()),
            channel: None,
        }))
    }
}
