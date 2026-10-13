use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use mcman_io::{checksum::Checksums, location::Location};
use mcman_store::StoredObject;
use tokio::sync::OnceCell;

use crate::{
    context::AppContext,
    package_cache::download::{copy_into_store, StoreDownloadError},
};

type CopyRequest = (Location, Option<Checksums>);
type StoredCopy = (Checksums, StoredObject);

#[derive(Debug, Default)]
pub struct CopiedLocations {
    copies: Mutex<HashMap<CopyRequest, Arc<OnceCell<StoredCopy>>>>,
}

impl CopiedLocations {
    pub async fn copy_into_store(
        &self,
        ctx: &AppContext,
        location: &Location,
        expected: Option<&Checksums>,
    ) -> Result<StoredCopy, StoreDownloadError> {
        let copy = self
            .copies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((location.clone(), expected.cloned()))
            .or_default()
            .clone();

        copy.get_or_try_init(|| copy_into_store(ctx, location, expected))
            .await
            .cloned()
    }
}
