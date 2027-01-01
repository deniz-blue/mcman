use std::{fmt, str::FromStr};

use mcman_kdl::{EntryDescription, ValueKind};
use miette::Diagnostic;
use thiserror::Error;
use url::Url;

use crate::addons::AddonKind;
use crate::satisfies::{exact_version, is_none_or_eq, is_none_or_match, Satisfies};
use crate::value::ModelValue;

const REPOSITORY: EntryDescription = EntryDescription::new(
    "repository",
    ValueKind::Domain(&ModelValue::AddonProject(AddonKind::GitHub)),
    "GitHub repository as `owner/name`",
);
pub(super) const TAG: EntryDescription = EntryDescription::new(
    "tag",
    ValueKind::Domain(&ModelValue::AddonVersion(AddonKind::GitHub)),
    "Release tag",
)
.with_default("Latest release");
const ASSET: EntryDescription = EntryDescription::new(
    "asset",
    ValueKind::Domain(&ModelValue::AddonFile(AddonKind::GitHub)),
    "File name, `*` matches anything. Required if the release has multiple files.",
)
.with_default("Only file in the release");

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RepositoryName {
    owner: String,
    name: String,
}

#[derive(Debug, Error, Diagnostic, PartialEq, Eq)]
#[error("`{text}` is not a GitHub repository: write `owner/name`, using only letters, digits, `-`, `_` and `.`")]
#[diagnostic(code(mcman::not_a_repository))]
pub struct InvalidRepositoryName {
    pub text: String,
}

impl RepositoryName {
    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn to_lowercase(&self) -> Self {
        Self {
            owner: self.owner.to_lowercase(),
            name: self.name.to_lowercase(),
        }
    }
}

impl FromStr for RepositoryName {
    type Err = InvalidRepositoryName;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_part = |part: &str| {
            !matches!(part, "" | "." | "..")
                && part
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
        };
        let (owner, name) = text
            .split_once('/')
            .filter(|(owner, name)| is_part(owner) && is_part(name))
            .ok_or_else(|| InvalidRepositoryName {
                text: text.to_owned(),
            })?;

        Ok(Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }
}

impl fmt::Display for RepositoryName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GitHubAddon {
    pub repository: RepositoryName,
    pub tag: Option<String>,
    pub asset: Option<String>,
}

impl GitHubAddon {
    pub fn latest_of(repository: RepositoryName) -> Self {
        Self {
            repository,
            tag: None,
            asset: None,
        }
    }

    pub(super) fn on_page(path: &[&str]) -> Option<Self> {
        let [owner, repository, rest @ ..] = path else {
            return None;
        };
        let (tag, asset) = match rest {
            ["releases", "tag", tag] => (Some(*tag), None),
            ["releases", "download", tag, asset] => (Some(*tag), Some(*asset)),
            [] | ["releases", ..] => (None, None),
            _ => return None,
        };

        Some(Self {
            repository: format!("{owner}/{}", repository.trim_end_matches(".git"))
                .parse()
                .ok()?,
            tag: tag.map(str::to_owned),
            asset: asset.map(str::to_owned),
        })
    }

    pub fn page(&self) -> Option<Url> {
        Url::parse(&format!("https://github.com/{}", self.repository)).ok()
    }

    pub fn version_page(&self) -> Option<Url> {
        let tag = exact_version(self.tag.as_deref())?;

        Url::parse(&format!("{}/releases/tag/{tag}", self.page()?)).ok()
    }
}

impl mcman_kdl::KdlVariant for GitHubAddon {
    const TYPE_NAME: &'static str = "github";
    const MEANING: &'static str = "GitHub release files";
}

impl mcman_kdl::KdlVariantRead for GitHubAddon {
    fn read_variant(reader: &mut mcman_kdl::Reader) -> Option<Self> {
        let repository = reader.required_parsed_argument_or_property(&REPOSITORY);
        let tag = reader.property(&TAG);
        let asset = reader.property(&ASSET);

        Some(Self {
            repository: repository?,
            tag,
            asset,
        })
    }
}

impl mcman_kdl::KdlWrite for GitHubAddon {
    fn write(&self, node: &mut mcman_kdl::KdlNode) {
        node.push(self.repository.to_string());
        mcman_kdl::push_property(node, &TAG, self.tag.as_deref());
        mcman_kdl::push_property(node, &ASSET, self.asset.as_deref());
    }
}

impl Satisfies for GitHubAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.repository == request.repository
            && is_none_or_eq(exact_version(request.tag.as_deref()), self.tag.as_deref())
            && is_none_or_match(request.asset.as_deref(), self.asset.as_deref())
    }
}
