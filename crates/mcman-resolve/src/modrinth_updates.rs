use std::collections::HashMap;

use mcman_api::{
    modrinth::{
        ModrinthClient, ModrinthFileUpdates, ModrinthHashAlgorithm, ModrinthVersion,
        ModrinthVersionType,
    },
    ApiError,
};
use tokio::sync::Mutex;

use crate::{addon::modrinth::ModrinthLookup, batch::Batch};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct UpdateFilters {
    pub loaders: Vec<String>,
    pub minecraft: Option<String>,
    pub least_stable: ModrinthVersionType,
}

#[derive(Default)]
pub struct ModrinthUpdates(Mutex<HashMap<UpdateFilters, Batch<ModrinthVersion>>>);

impl ModrinthUpdates {
    pub async fn include_in_next_fetch(
        &self,
        lookup: &ModrinthLookup<'_>,
        held: &ModrinthVersion,
        follows_latest: bool,
    ) {
        let Some(file) = held.primary_file() else {
            return;
        };
        let filters = lookup.update_filters(held, follows_latest);
        let mut groups = self.0.lock().await;
        groups
            .entry(filters)
            .or_default()
            .want([file.hashes.sha512.clone()]);
    }

    pub async fn newer_than(
        &self,
        lookup: &ModrinthLookup<'_>,
        held: &ModrinthVersion,
        follows_latest: bool,
    ) -> Result<Option<ModrinthVersion>, ApiError> {
        let Some(file) = held.primary_file() else {
            return Ok(None);
        };
        let filters = lookup.update_filters(held, follows_latest);
        let mut groups = self.0.lock().await;
        let batch = groups.entry(filters.clone()).or_default();
        batch.want([file.hashes.sha512.clone()]);
        let unasked = batch.unasked();
        if !unasked.is_empty() {
            batch.answer_by_name(fetch_updates(lookup.client(), filters, unasked).await?);
        }
        let newest = batch.get(&file.hashes.sha512);

        Ok(newest.filter(|newest| newest.date_published > held.date_published))
    }
}

async fn fetch_updates(
    client: &ModrinthClient,
    filters: UpdateFilters,
    sha512: Vec<String>,
) -> Result<HashMap<String, ModrinthVersion>, ApiError> {
    let version_types = [
        ModrinthVersionType::Release,
        ModrinthVersionType::Beta,
        ModrinthVersionType::Alpha,
    ]
    .into_iter()
    .filter(|version_type| version_type.is_at_least(filters.least_stable))
    .collect();
    let request = ModrinthFileUpdates {
        hashes: sha512,
        algorithm: ModrinthHashAlgorithm::Sha512,
        loaders: filters.loaders,
        game_versions: filters.minecraft.into_iter().collect(),
        version_types,
    };

    client.latest_versions_of_files(&request).await
}
