use mcman_api::{
    modrinth::{ModrinthClient, ModrinthVersion, ModrinthVersionId},
    ApiError,
};
use mcman_model::{
    addons::{modrinth::looks_like_version_id, version_request::VersionRequest},
    flat::FlatManifest,
};
use tokio::sync::Mutex;

use crate::resolve::{
    batch::Batch,
    modrinth_projects::{declared_addons, IDS_PER_REQUEST},
};

#[derive(Default)]
pub struct ModrinthVersions(Mutex<Batch<ModrinthVersion>>);

impl ModrinthVersions {
    pub async fn include_in_next_fetch(&self, ids: Vec<String>) {
        self.0.lock().await.want(ids);
    }

    pub async fn version(
        &self,
        client: &ModrinthClient,
        id: &str,
    ) -> Result<Option<ModrinthVersion>, ApiError> {
        let mut batch = self.0.lock().await;
        batch.want([id.to_owned()]);
        let unasked: Vec<ModrinthVersionId> =
            batch.unasked().into_iter().map(ModrinthVersionId).collect();
        let fetched = fetch_versions(client, &unasked).await?;
        batch.answer(fetched, |version| [version.id.to_string()]);

        Ok(batch.get(id))
    }
}

pub(crate) async fn fetch_versions(
    client: &ModrinthClient,
    ids: &[ModrinthVersionId],
) -> Result<Vec<ModrinthVersion>, ApiError> {
    let mut versions = Vec::new();

    for ids in ids.chunks(IDS_PER_REQUEST) {
        versions.extend(client.versions_by_id(ids).await?);
    }

    Ok(versions)
}

pub(super) fn declared_in(manifest: &FlatManifest) -> Vec<String> {
    declared_addons(manifest)
        .filter_map(|addon| VersionRequest::of(addon.version.as_deref()).exact())
        .filter(|pin| looks_like_version_id(pin))
        .map(str::to_owned)
        .collect()
}
