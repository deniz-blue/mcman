use std::path::Path;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    download::{download_file, FileDownload},
};
use reqwest_middleware::ClientWithMiddleware;
use roxmltree::{Document, Node};
use serde::Serialize;

use crate::{get_text, ApiError};

pub use crate::maven_coordinate::{MavenCoordinate, MavenCoordinateError};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MavenMetadata {
    pub latest: Option<String>,
    pub release: Option<String>,
    pub versions: Vec<String>,
}

pub struct MavenClient {
    http: ClientWithMiddleware,
    repository: String,
}

impl MavenClient {
    pub fn new(http: ClientWithMiddleware, repository: impl Into<String>) -> Self {
        Self {
            http,
            repository: repository.into(),
        }
    }

    pub async fn metadata(&self, group: &str, artifact: &str) -> Result<MavenMetadata, ApiError> {
        let url = self.metadata_url(group, artifact);
        let xml = get_text(&self.http, &url).await?;

        parse_metadata(&xml, &url)
    }

    pub async fn metadata_xml(&self, group: &str, artifact: &str) -> Result<String, ApiError> {
        get_text(&self.http, &self.metadata_url(group, artifact)).await
    }

    fn metadata_url(&self, group: &str, artifact: &str) -> String {
        format!(
            "{}/{}/{artifact}/maven-metadata.xml",
            self.repository.trim_end_matches('/'),
            group.replace('.', "/"),
        )
    }

    pub fn artifact_url(&self, coordinate: &MavenCoordinate) -> String {
        format!(
            "{}/{}",
            self.repository.trim_end_matches('/'),
            coordinate.path()
        )
    }

    pub async fn sha1_sidecar(&self, coordinate: &MavenCoordinate) -> Result<Checksums, ApiError> {
        let url = format!("{}.sha1", self.artifact_url(coordinate));
        let text = get_text(&self.http, &url).await?;
        let digest = text.split_whitespace().next().unwrap_or_default();

        Checksums::new(ChecksumAlgorithm::Sha1, digest.to_owned())
            .map_err(|source| ApiError::InvalidChecksum { url, source })
    }

    pub async fn download(
        &self,
        coordinate: &MavenCoordinate,
        destination: &Path,
    ) -> Result<FileDownload, ApiError> {
        let checksums = self.sha1_sidecar(coordinate).await?;

        self.download_expecting(coordinate, destination, None, &checksums)
            .await
    }

    pub async fn download_expecting(
        &self,
        coordinate: &MavenCoordinate,
        destination: &Path,
        size: Option<u64>,
        checksums: &Checksums,
    ) -> Result<FileDownload, ApiError> {
        Ok(download_file(
            &self.http,
            &self.artifact_url(coordinate),
            destination,
            size,
            Some(checksums),
        )
        .await?)
    }
}

fn parse_metadata(xml: &str, url: &str) -> Result<MavenMetadata, ApiError> {
    let document = Document::parse(xml).map_err(|source| ApiError::Xml {
        url: url.to_owned(),
        source,
    })?;
    let versioning =
        child(document.root_element(), "versioning").ok_or_else(|| ApiError::MissingElement {
            url: url.to_owned(),
            element: "versioning",
        })?;

    Ok(MavenMetadata {
        latest: child_text(versioning, "latest"),
        release: child_text(versioning, "release"),
        versions: child(versioning, "versions")
            .into_iter()
            .flat_map(|versions| versions.children())
            .filter(|node| node.has_tag_name("version"))
            .filter_map(|node| node.text())
            .map(str::to_owned)
            .collect(),
    })
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.has_tag_name(name))
}

fn child_text(node: Node, name: &str) -> Option<String> {
    child(node, name)?.text().map(str::to_owned)
}
