use std::{fmt, path::Path, str::FromStr};

use crate::{core::fs::FsError, store::error::StoreError};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ObjectKey(pub blake3::Hash);

impl ObjectKey {
    pub fn to_hex(&self) -> String {
        self.0.to_hex().to_string()
    }

    pub async fn of_file(path: &Path) -> Result<Self, StoreError> {
        let source = path.to_owned();
        let hash = tokio::task::spawn_blocking(move || {
            let mut hasher = blake3::Hasher::new();
            hasher.update_reader(std::fs::File::open(&source)?)?;
            Ok::<_, std::io::Error>(hasher.finalize())
        })
        .await
        .expect("hashing should not panic")
        .map_err(FsError::wrap("could not read", path))?;

        Ok(ObjectKey(hash))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PackageId(pub blake3::Hash);

impl fmt::Display for PackageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_hex())
    }
}

impl Default for ObjectKey {
    fn default() -> Self {
        ObjectKey(blake3::Hash::from_bytes([0; 32]))
    }
}

impl FromStr for ObjectKey {
    type Err = StoreError;

    fn from_str(hex: &str) -> Result<Self, Self::Err> {
        blake3::Hash::from_hex(hex)
            .map(ObjectKey)
            .map_err(|_| StoreError::NotAHash {
                hex: hex.to_owned(),
            })
    }
}

impl From<blake3::Hash> for ObjectKey {
    fn from(hash: blake3::Hash) -> Self {
        ObjectKey(hash)
    }
}
