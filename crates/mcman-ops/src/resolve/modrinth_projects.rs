use std::collections::{BTreeSet, HashMap, HashSet};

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
    missing: HashSet<ModrinthProjectId>,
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
        let found = self
            .projects(client, std::slice::from_ref(id_or_slug))
            .await?;

        Ok(found.into_iter().next())
    }

    pub async fn projects(
        &self,
        client: &ModrinthClient,
        ids_or_slugs: &[ModrinthProjectId],
    ) -> Result<Vec<ModrinthProject>, ApiError> {
        let mut lookups = self.0.lock().await;
        lookups.wanted.extend_from_slice(ids_or_slugs);
        lookups.fetch_wanted(client).await?;

        Ok(ids_or_slugs
            .iter()
            .filter_map(|asked| lookups.get(asked).cloned())
            .collect())
    }
}

impl ProjectLookups {
    async fn fetch_wanted(&mut self, client: &ModrinthClient) -> Result<(), ApiError> {
        let unasked: BTreeSet<&str> = self
            .wanted
            .iter()
            .filter(|wanted| self.get(wanted).is_none() && !self.missing.contains(wanted))
            .map(|wanted| wanted.0.as_str())
            .collect();
        let unasked: Vec<ModrinthProjectId> = unasked
            .into_iter()
            .map(|id| ModrinthProjectId(id.to_owned()))
            .collect();
        if !unasked.is_empty() {
            let fetched = fetch_projects(client, &unasked).await?;
            self.found
                .extend(fetched.into_iter().map(|found| (found.id.clone(), found)));
        }
        let missing: Vec<ModrinthProjectId> = unasked
            .into_iter()
            .filter(|asked| self.get(asked).is_none())
            .collect();
        self.missing.extend(missing);
        self.wanted.clear();

        Ok(())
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
