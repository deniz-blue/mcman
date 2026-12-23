use std::collections::{BTreeSet, HashMap};

use mcman_api::{
    modrinth::{ModrinthClient, ModrinthProject, ModrinthProjectId},
    ApiError,
};
use mcman_model::{addons::AddonSource, flat::FlatManifest};
use tokio::sync::Mutex;

// Modrinth's limit on the length of a request url is not documented; 100 ids stay well under 8 kB.
pub(crate) const IDS_PER_REQUEST: usize = 100;

#[derive(Default)]
pub struct ModrinthProjects(Mutex<ProjectLookups>);

#[derive(Default)]
struct ProjectLookups {
    wanted: Vec<ModrinthProjectId>,
    found: HashMap<ModrinthProjectId, ModrinthProject>,
}

impl ProjectLookups {
    fn get(&self, id_or_slug: &ModrinthProjectId) -> Option<&ModrinthProject> {
        self.found
            .get(id_or_slug)
            .or_else(|| self.found.values().find(|found| found.slug == id_or_slug.0))
    }
}

impl ModrinthProjects {
    pub async fn include_in_next_fetch(&self, projects: Vec<ModrinthProjectId>) {
        self.0.lock().await.wanted.extend(projects);
    }

    pub async fn project(
        &self,
        client: &ModrinthClient,
        id_or_slug: &ModrinthProjectId,
    ) -> Result<Option<ModrinthProject>, ApiError> {
        let mut lookups = self.0.lock().await;

        if lookups.get(id_or_slug).is_none() {
            lookups.wanted.push(id_or_slug.clone());
            let fetched = fetch_projects(client, &lookups.wanted).await?;
            lookups.wanted.clear();
            lookups
                .found
                .extend(fetched.into_iter().map(|found| (found.id.clone(), found)));
        }

        Ok(lookups.get(id_or_slug).cloned())
    }
}

pub(crate) async fn fetch_projects(
    client: &ModrinthClient,
    ids: &[ModrinthProjectId],
) -> Result<Vec<ModrinthProject>, ApiError> {
    let mut projects = Vec::new();

    for ids in ids.chunks(IDS_PER_REQUEST) {
        projects.extend(client.projects_by_id(ids).await?);
    }

    Ok(projects)
}

pub(crate) fn declared_in(manifest: &FlatManifest) -> Vec<ModrinthProjectId> {
    let ids: BTreeSet<&str> = manifest
        .targets
        .iter()
        .flat_map(|target| {
            let uses = target.scope.addons().map(|(addon, _)| &addon.source);
            let inputs = target
                .scope
                .packages()
                .flat_map(|(package, _)| package.inputs.iter().map(|input| &input.value));

            uses.chain(inputs)
        })
        .filter_map(|source| match source {
            AddonSource::Modrinth(addon) => Some(addon.id.as_str()),
            _ => None,
        })
        .collect();

    ids.into_iter()
        .map(|id| ModrinthProjectId(id.to_owned()))
        .collect()
}
