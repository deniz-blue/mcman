use std::collections::BTreeMap;

use serde::Deserialize;
use serde_with::{serde_as, DefaultOnError, OneOrMany};

use super::{dependency, Loader};
use crate::{DeclaredMod, DependencyKind};

#[serde_as]
#[derive(Deserialize, Default)]
#[serde(transparent)]
struct VersionRanges(#[serde_as(as = "BTreeMap<_, OneOrMany<_>>")] BTreeMap<String, Vec<String>>);

#[serde_as]
#[derive(Deserialize)]
pub struct FabricMod {
    id: String,
    #[serde_as(as = "DefaultOnError")]
    #[serde(default)]
    name: Option<String>,
    version: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: VersionRanges,
    #[serde(default)]
    recommends: VersionRanges,
    #[serde(default)]
    suggests: VersionRanges,
    #[serde(default)]
    conflicts: VersionRanges,
    #[serde(default)]
    breaks: VersionRanges,
}

impl From<FabricMod> for DeclaredMod {
    fn from(file: FabricMod) -> Self {
        let dependencies = [
            (file.depends, DependencyKind::Required),
            (file.recommends, DependencyKind::Optional),
            (file.suggests, DependencyKind::Optional),
            (file.conflicts, DependencyKind::Discouraged),
            (file.breaks, DependencyKind::Incompatible),
        ];

        Self {
            loader: Loader::Fabric,
            id: file.id,
            name: file.name,
            version: file.version,
            provides: file.provides,
            dependencies: dependencies
                .into_iter()
                .flat_map(|(found, kind)| {
                    let found = found.0.into_iter();
                    found.map(move |(id, ranges)| dependency(id, kind, ranges))
                })
                .collect(),
        }
    }
}
