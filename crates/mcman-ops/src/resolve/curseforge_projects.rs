use std::collections::HashMap;

use mcman_api::{
    curseforge::{CurseForgeClient, CurseForgeMod, MODS_CLASS},
    ApiError,
};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct CurseForgeProjects(Mutex<ProjectLookups>);

#[derive(Default)]
struct ProjectLookups {
    wanted: HashMap<String, Option<u64>>,
    found: HashMap<String, Option<CurseForgeMod>>,
}

impl CurseForgeProjects {
    pub async fn include_in_next_fetch(&self, id_or_slug: &str, file: Option<u64>) {
        let mut lookups = self.0.lock().await;
        lookups.wanted.insert(id_or_slug.to_owned(), file);
    }

    pub async fn fetch_included(&self, client: &CurseForgeClient) -> Result<(), ApiError> {
        self.0.lock().await.fetch_wanted(client).await
    }

    pub async fn project(
        &self,
        client: &CurseForgeClient,
        id_or_slug: &str,
    ) -> Result<Option<CurseForgeMod>, ApiError> {
        let mut lookups = self.0.lock().await;

        if !lookups.found.contains_key(id_or_slug) {
            lookups.wanted.entry(id_or_slug.to_owned()).or_default();
            lookups.fetch_wanted(client).await?;
        }

        Ok(lookups.found.get(id_or_slug).cloned().flatten())
    }
}

impl ProjectLookups {
    async fn fetch_wanted(&mut self, client: &CurseForgeClient) -> Result<(), ApiError> {
        let unasked: Vec<(String, Option<u64>)> = self
            .wanted
            .iter()
            .filter(|(project, _)| !self.found.contains_key(*project))
            .map(|(project, file)| (project.clone(), *file))
            .collect();
        let files_of_slugs: Vec<u64> = unasked
            .iter()
            .filter(|(project, _)| project.parse::<u64>().is_err())
            .filter_map(|(_, file)| *file)
            .collect();
        let project_of_file: HashMap<u64, u64> = match files_of_slugs.is_empty() {
            true => HashMap::new(),
            false => client
                .files_by_id(&files_of_slugs)
                .await?
                .into_iter()
                .map(|file| (file.id, file.mod_id))
                .collect(),
        };
        let id_of = |project: &str, file: Option<u64>| {
            let of_file = || file.and_then(|file| project_of_file.get(&file).copied());

            project.parse::<u64>().ok().or_else(of_file)
        };
        let mut ids: Vec<u64> = unasked
            .iter()
            .filter_map(|(project, file)| id_of(project, *file))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let mods = match ids.is_empty() {
            true => Vec::new(),
            false => client.mods(&ids).await?,
        };

        for (project, file) in &unasked {
            let found = match id_of(project, *file) {
                Some(id) => mods.iter().find(|found| found.id == id).cloned(),
                None => mod_with_slug(client, project).await?,
            };
            self.found.insert(project.clone(), found);
        }
        self.wanted.clear();

        Ok(())
    }
}

pub(crate) async fn mod_with_slug(
    client: &CurseForgeClient,
    slug: &str,
) -> Result<Option<CurseForgeMod>, ApiError> {
    let mut found = client.mods_with_slug(slug).await?;
    found.sort_by_key(|found| found.class_id != Some(MODS_CLASS));

    Ok(found.into_iter().next())
}
