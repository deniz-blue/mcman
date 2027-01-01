use mcman_kdl::{EntryDescription, ValueKind};
use url::Url;

use crate::addons::AddonKind;
use crate::satisfies::exact_version;
use crate::value::ModelValue;

const GROUP: EntryDescription = EntryDescription::new("group", ValueKind::Text, "Maven group ID");
const ARTIFACT: EntryDescription = EntryDescription::new(
    "artifact",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::Maven)),
    "Maven artifact ID",
);
const REPOSITORY: EntryDescription =
    EntryDescription::new("repository", ValueKind::Url, "Maven repository URL")
        .with_default("Maven Central");
pub(super) const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::Maven)),
    "Version name",
)
.with_default("Latest release");
const CLASSIFIER: EntryDescription =
    EntryDescription::new("classifier", ValueKind::Text, "Artifact classifier");
const EXTENSION: EntryDescription =
    EntryDescription::new("extension", ValueKind::Text, "File extension").with_default("jar");

addon_source! {
    MavenAddon("maven", "Maven repository artifacts") {
        group: String = required_argument_or_property(GROUP) => same,
        artifact: String = required_argument_or_property(ARTIFACT) => same,
        repository: Option<String> = property(REPOSITORY) => same,
        version: Option<String> = property(VERSION) => exact,
        classifier: Option<String> = property(CLASSIFIER) => same,
        extension: Option<String> = property(EXTENSION) => same,
    }
}

const MAVEN_CENTRAL_HOSTS: [&str; 2] = ["repo1.maven.org", "repo.maven.apache.org"];

impl MavenAddon {
    pub(super) fn on_page(host: &str, path: &[&str]) -> Option<Self> {
        match (host, path) {
            ("central.sonatype.com" | "mvnrepository.com", ["artifact", group, artifact, ..]) => {
                Some(Self::latest_of((*group).to_owned(), artifact, None))
            }
            (_, [folders @ .., artifact, "maven-metadata.xml"]) => {
                Self::in_repository(host, folders, artifact)
            }
            _ => None,
        }
    }

    fn in_repository(host: &str, folders: &[&str], artifact: &str) -> Option<Self> {
        let is_central = MAVEN_CENTRAL_HOSTS.contains(&host) && folders.first() == Some(&"maven2");
        let group_starts_at = if is_central {
            1
        } else {
            folders.iter().position(|folder| {
                ["com", "org", "net", "io", "me", "dev", "de"].contains(folder)
            })?
        };
        let (repository, group) = folders.split_at(group_starts_at);
        let repository =
            (!is_central).then(|| format!("https://{}", [&[host], repository].concat().join("/")));

        (!group.is_empty()).then(|| Self::latest_of(group.join("."), artifact, repository))
    }

    fn latest_of(group: String, artifact: &str, repository: Option<String>) -> Self {
        Self {
            group,
            artifact: artifact.to_owned(),
            repository,
            version: None,
            classifier: None,
            extension: None,
        }
    }

    pub fn page(&self) -> Option<Url> {
        let is_named = !self.group.is_empty() && !self.artifact.is_empty();
        if self.repository.is_some() || !is_named {
            return None;
        }

        Url::parse(&format!(
            "https://central.sonatype.com/artifact/{}/{}",
            self.group, self.artifact
        ))
        .ok()
    }

    pub fn version_page(&self) -> Option<Url> {
        let version = exact_version(self.version.as_deref())?;

        Url::parse(&format!("{}/{version}", self.page()?)).ok()
    }
}
