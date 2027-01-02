use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
};
use reqwest_middleware::ClientWithMiddleware;
use serde::de::DeserializeOwned;

use crate::packweave::{
    content::PackweaveContent,
    error::PackweaveError,
    pack::{PackweaveIndex, PackweaveIndexFile, PackweaveManifest, INDEX_JSON},
};

pub struct PackweavePackReader {
    location: Location,
    manifest: PackweaveManifest,
}

impl PackweavePackReader {
    pub fn parse(location: Location, modpack_json: &[u8]) -> Result<Self, PackweaveError> {
        location.check_stays_in_its_folder()?;
        let manifest = parse_json(&location, modpack_json)?;

        Ok(Self { location, manifest })
    }

    pub fn manifest(&self) -> &PackweaveManifest {
        &self.manifest
    }

    pub async fn fetch_index(
        &self,
        http: &ClientWithMiddleware,
    ) -> Result<PackweaveIndex, PackweaveError> {
        let location = self.location.file_beside(INDEX_JSON)?;
        let bytes = location.read_bytes(http).await?;

        parse_json(&location, &bytes)
    }

    pub async fn read_content(
        &self,
        http: &ClientWithMiddleware,
        file: &PackweaveIndexFile,
    ) -> Result<PackweaveContent, PackweaveError> {
        let location = self.location.file_beside(&file.path.to_string())?;
        let bytes = location.read_bytes(http).await?;

        Checksums::new(ChecksumAlgorithm::Sha1, file.sha1.clone())
            .map_err(PackweaveError::invalid_checksums(&file.path))?
            .verify(&location, &bytes)?;

        parse_json(&location, &bytes)
    }
}

fn parse_json<T: DeserializeOwned>(location: &Location, bytes: &[u8]) -> Result<T, PackweaveError> {
    serde_json::from_slice(bytes).map_err(|source| PackweaveError::Json {
        location: location.clone(),
        source,
    })
}
