use std::collections::HashMap;

use mcman_api::{
    modrinth::{ModrinthClient, ModrinthHashAlgorithm, ModrinthVersion, ModrinthVersionId},
    ApiError,
};
use mcman_model::{
    addons::modrinth::{looks_like_version_id, ModrinthAddon},
    flat::FlatManifest,
    satisfies::exact_version,
};
use miette::{IntoDiagnostic, Result};
use tokio::sync::Mutex;

use crate::{
    batch::Batch,
    context::AppContext,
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

pub async fn fetch_versions(
    client: &ModrinthClient,
    ids: &[ModrinthVersionId],
) -> Result<Vec<ModrinthVersion>, ApiError> {
    let mut versions = Vec::new();

    for ids in ids.chunks(IDS_PER_REQUEST) {
        versions.extend(client.versions_by_id(ids).await?);
    }

    Ok(versions)
}

pub async fn identify_files(
    ctx: &AppContext,
    sha512: &[String],
) -> Result<HashMap<String, ModrinthAddon>> {
    let mut files = HashMap::new();
    let mut unknown = Vec::new();
    for hash in sha512 {
        let records = ctx.store.packages();
        match records
            .read_record_of_file::<(String, String)>(hash)
            .await
            .into_diagnostic()?
        {
            Some((project, version)) => {
                files.insert(hash.clone(), ModrinthAddon::new(project, Some(version)));
            }
            None => unknown.push(hash.clone()),
        }
    }
    if unknown.is_empty() {
        return Ok(files);
    }

    let found = ctx
        .modrinth()
        .versions_of_files(&unknown, ModrinthHashAlgorithm::Sha512)
        .await
        .into_diagnostic()?;
    files.extend(found.into_iter().map(|(hash, version)| {
        let file = ModrinthAddon::new(version.project_id.to_string(), Some(version.id.0));

        (hash, file)
    }));

    Ok(files)
}

pub(super) fn ids_in_manifest(manifest: &FlatManifest) -> Vec<String> {
    declared_addons(manifest)
        .filter_map(|addon| exact_version(addon.version.as_deref()))
        .filter(|pin| looks_like_version_id(pin))
        .map(str::to_owned)
        .collect()
}
