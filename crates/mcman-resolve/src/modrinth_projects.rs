use std::collections::BTreeSet;

use mcman_api::{
    modrinth::{ModrinthClient, ModrinthProject, ModrinthProjectId, ModrinthProjectType},
    ApiError,
};
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonSource},
    flat::FlatManifest,
    project_kind::ProjectKind,
};
use tokio::sync::Mutex;

use crate::batch::Batch;

// Modrinth's limit on the length of a request url is not documented; 100 ids stay well under 8 kB.
pub(crate) const IDS_PER_REQUEST: usize = 100;

#[derive(Default)]
pub struct ModrinthProjects(Mutex<Batch<ModrinthProject>>);

impl ModrinthProjects {
    pub async fn include_in_next_fetch(&self, projects: Vec<ModrinthProjectId>) {
        let names = projects.into_iter().map(|project| project.0);
        self.0.lock().await.want(names);
    }

    pub async fn project(
        &self,
        client: &ModrinthClient,
        id_or_slug: &ModrinthProjectId,
    ) -> Result<Option<ModrinthProject>, ApiError> {
        let found = self
            .projects(client, std::slice::from_ref(id_or_slug))
            .await?;

        Ok(found.into_iter().next())
    }

    pub async fn loaders_to_filter_by(
        &self,
        client: &ModrinthClient,
        project: &ModrinthProjectId,
        written_loader: Option<&str>,
        otherwise: Vec<String>,
    ) -> Result<Vec<String>, ApiError> {
        if let Some(loader) = written_loader {
            return Ok(vec![loader.to_owned()]);
        }
        if otherwise.is_empty() {
            return Ok(otherwise);
        }
        let found = self.project(client, project).await?;

        Ok(match found.as_ref().and_then(kind_without_a_mod_loader) {
            Some(_) => Vec::new(),
            None => otherwise,
        })
    }

    pub async fn projects(
        &self,
        client: &ModrinthClient,
        ids_or_slugs: &[ModrinthProjectId],
    ) -> Result<Vec<ModrinthProject>, ApiError> {
        let mut batch = self.0.lock().await;
        batch.want(ids_or_slugs.iter().map(|asked| asked.0.clone()));
        let unasked: Vec<ModrinthProjectId> =
            batch.unasked().into_iter().map(ModrinthProjectId).collect();
        let fetched = fetch_projects(client, &unasked).await?;
        batch.answer(fetched, |project| {
            [project.id.to_string(), project.slug.clone()]
        });

        Ok(ids_or_slugs
            .iter()
            .filter_map(|asked| batch.get(&asked.0))
            .collect())
    }
}

pub fn kind_without_a_mod_loader(project: &ModrinthProject) -> Option<ProjectKind> {
    match project.project_type.as_ref()? {
        ModrinthProjectType::ResourcePack => Some(ProjectKind::ResourcePack),
        ModrinthProjectType::Shader => Some(ProjectKind::Shader),
        ModrinthProjectType::Mod
        | ModrinthProjectType::Modpack
        | ModrinthProjectType::DataPack
        | ModrinthProjectType::Plugin
        | ModrinthProjectType::Other(_) => None,
    }
}

pub async fn fetch_projects(
    client: &ModrinthClient,
    ids: &[ModrinthProjectId],
) -> Result<Vec<ModrinthProject>, ApiError> {
    let mut projects = Vec::new();

    for ids in ids.chunks(IDS_PER_REQUEST) {
        projects.extend(client.projects_by_id(ids).await?);
    }

    Ok(projects)
}

pub(super) fn declared_addons(manifest: &FlatManifest) -> impl Iterator<Item = &ModrinthAddon> {
    manifest
        .targets
        .iter()
        .flat_map(|target| {
            let uses = target.scope.addons().map(|(addon, _)| &addon.source);
            let inputs = target
                .scope
                .packages()
                .flat_map(|(package, _)| package.inputs.iter().map(|input| &input.value.source));

            uses.chain(inputs)
        })
        .filter_map(|source| match source {
            AddonSource::Modrinth(addon) => Some(addon),
            _ => None,
        })
}

pub(super) fn ids_in_manifest(manifest: &FlatManifest) -> Vec<ModrinthProjectId> {
    let ids: BTreeSet<&str> = declared_addons(manifest)
        .map(|addon| addon.id.as_str())
        .collect();

    ids.into_iter()
        .map(|id| ModrinthProjectId(id.to_owned()))
        .collect()
}
