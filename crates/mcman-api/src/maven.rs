use std::path::Path;

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    download::{download_file, FileDownload},
};
use reqwest_middleware::ClientWithMiddleware;
use roxmltree::{Document, Node};
use serde::Serialize;

use crate::{get_text, get_text_if_found, ApiError};

pub use crate::maven_coordinate::{MavenCoordinate, MavenCoordinateError};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MavenMetadata {
    pub latest: Option<String>,
    pub release: Option<String>,
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedFile {
    pub url: String,
    pub file_name: String,
    pub checksums: Checksums,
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

    pub async fn find_metadata(
        &self,
        group: &str,
        artifact: &str,
    ) -> Result<Option<MavenMetadata>, ApiError> {
        let url = self.metadata_url(group, artifact);
        let xml = get_text_if_found(&self.http, &url).await?;

        xml.map(|xml| parse_metadata(&xml, &url)).transpose()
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

    /// The files of a `-SNAPSHOT` version carry a timestamp in their name where the version
    /// says `SNAPSHOT`.
    pub async fn snapshot_artifact_url(
        &self,
        coordinate: &MavenCoordinate,
    ) -> Result<String, ApiError> {
        let directory = format!(
            "{}/{}",
            self.repository.trim_end_matches('/'),
            coordinate.directory()
        );
        let url = format!("{directory}/maven-metadata.xml");
        let version = match get_text_if_found(&self.http, &url).await? {
            Some(xml) => snapshot_file_version(&xml, &url, coordinate)?,
            None => None,
        };
        let file = MavenCoordinate {
            version: version.unwrap_or_else(|| coordinate.version.clone()),
            ..coordinate.clone()
        };

        Ok(format!("{directory}/{}", file.file_name()))
    }

    pub async fn sha1_sidecar(&self, coordinate: &MavenCoordinate) -> Result<Checksums, ApiError> {
        let url = format!("{}.sha1", self.artifact_url(coordinate));
        let text = get_text(&self.http, &url).await?;

        parse_sha1(&text, url)
    }

    pub async fn published(
        &self,
        coordinate: &MavenCoordinate,
    ) -> Result<Option<PublishedFile>, ApiError> {
        let url = self.artifact_url(coordinate);

        Ok(self
            .sha1_of_file(&url)
            .await?
            .map(|checksums| PublishedFile {
                checksums,
                file_name: coordinate.file_name(),
                url,
            }))
    }

    pub async fn sha1_of_file(&self, file_url: &str) -> Result<Option<Checksums>, ApiError> {
        let url = format!("{file_url}.sha1");

        get_text_if_found(&self.http, &url)
            .await?
            .map(|text| parse_sha1(&text, url))
            .transpose()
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

fn parse_sha1(text: &str, url: String) -> Result<Checksums, ApiError> {
    let digest = text.split_whitespace().next().unwrap_or_default();

    Checksums::new(ChecksumAlgorithm::Sha1, digest.to_owned())
        .map_err(|source| ApiError::InvalidChecksum { url, source })
}

fn snapshot_file_version(
    xml: &str,
    url: &str,
    coordinate: &MavenCoordinate,
) -> Result<Option<String>, ApiError> {
    let document = Document::parse(xml).map_err(|source| ApiError::Xml {
        url: url.to_owned(),
        source,
    })?;
    let Some(versioning) = child(document.root_element(), "versioning") else {
        return Ok(None);
    };
    let listed = child(versioning, "snapshotVersions")
        .into_iter()
        .flat_map(|versions| versions.children())
        .find(|node| {
            child_text(*node, "extension").as_deref() == Some(coordinate.extension())
                && child_text(*node, "classifier") == coordinate.classifier
        })
        .and_then(|node| child_text(node, "value"));
    let timestamped = || {
        let snapshot = child(versioning, "snapshot")?;
        let base = coordinate.version.strip_suffix("SNAPSHOT")?;

        Some(format!(
            "{base}{}-{}",
            child_text(snapshot, "timestamp")?,
            child_text(snapshot, "buildNumber")?,
        ))
    };

    Ok(listed.or_else(timestamped))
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
