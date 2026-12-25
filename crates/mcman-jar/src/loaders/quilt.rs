use std::collections::BTreeMap;

use serde::Deserialize;
use serde_with::{serde_as, OneOrMany};

use super::{dependency, Loader};
use crate::{DeclaredMod, Dependency, DependencyKind};

#[derive(Deserialize)]
pub struct QuiltMod {
    quilt_loader: QuiltLoader,
}

#[derive(Deserialize)]
struct QuiltLoader {
    id: String,
    version: Option<String>,
    #[serde(default)]
    metadata: Metadata,
    #[serde(default)]
    provides: Vec<Reference>,
    #[serde(default)]
    depends: Vec<References>,
    #[serde(default)]
    breaks: Vec<References>,
}

#[derive(Deserialize, Default)]
struct Metadata {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum References {
    AnyOf(Vec<Reference>),
    One(Reference),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reference {
    Id(String),
    Detailed {
        id: String,
        #[serde(default)]
        versions: Versions,
        #[serde(default)]
        optional: bool,
    },
}

#[serde_as]
#[derive(Deserialize)]
#[serde(untagged)]
enum Versions {
    Listed(#[serde_as(as = "OneOrMany<_>")] Vec<String>),
    Grouped(#[serde_as(as = "BTreeMap<_, OneOrMany<_>>")] BTreeMap<String, Vec<String>>),
}

impl Default for Versions {
    fn default() -> Self {
        Self::Listed(Vec::new())
    }
}

impl From<Versions> for Vec<String> {
    fn from(versions: Versions) -> Self {
        match versions {
            Versions::Listed(ranges) => ranges,
            Versions::Grouped(groups) => groups.into_values().flatten().collect(),
        }
    }
}

impl Reference {
    fn id(self) -> String {
        match self {
            Self::Id(id) | Self::Detailed { id, .. } => id,
        }
    }

    fn dependency(self, kind: DependencyKind) -> Dependency {
        match self {
            Self::Id(id) => dependency(id, kind, Vec::new()),
            Self::Detailed {
                id,
                versions,
                optional,
            } => {
                let kind = if optional { kind.optional() } else { kind };
                dependency(id, kind, versions.into())
            }
        }
    }
}

impl References {
    fn dependencies(self, kind: DependencyKind) -> Vec<Dependency> {
        match self {
            Self::One(reference) => vec![reference.dependency(kind)],
            Self::AnyOf(references) => {
                let references = references.into_iter();
                references
                    .map(|reference| reference.dependency(kind.optional()))
                    .collect()
            }
        }
    }
}

impl DependencyKind {
    const fn optional(self) -> Self {
        match self {
            Self::Required => Self::Optional,
            kind => kind,
        }
    }
}

impl From<QuiltMod> for DeclaredMod {
    fn from(file: QuiltMod) -> Self {
        let loader = file.quilt_loader;
        let depends = loader.depends.into_iter();
        let breaks = loader.breaks.into_iter();

        Self {
            loader: Loader::Quilt,
            id: loader.id,
            name: loader.metadata.name,
            version: loader.version,
            provides: loader.provides.into_iter().map(Reference::id).collect(),
            dependencies: depends
                .flat_map(|found| found.dependencies(DependencyKind::Required))
                .chain(breaks.flat_map(|found| found.dependencies(DependencyKind::Incompatible)))
                .collect(),
        }
    }
}
