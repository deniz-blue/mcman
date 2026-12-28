use std::collections::BTreeMap;

use mcman_types::Side;
use serde::Deserialize;
use serde_with::{serde_as, DefaultOnError, OneOrMany};

use super::{declared_mod, Loader};
use crate::{Declared, DeclaredMod, Dependency, DependencyKind, ProvidedMod, VersionRange};

#[serde_as]
#[derive(Deserialize, Default)]
#[serde(transparent)]
struct Wanted(#[serde_as(as = "BTreeMap<_, OneOrMany<_>>")] BTreeMap<String, Vec<String>>);

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum FabricEnvironment {
    Client,
    Server,
    #[serde(other)]
    Either,
}

impl From<FabricEnvironment> for Side {
    fn from(environment: FabricEnvironment) -> Self {
        match environment {
            FabricEnvironment::Client => Self::Client,
            FabricEnvironment::Server => Self::Server,
            FabricEnvironment::Either => Self::Both,
        }
    }
}

#[serde_as]
#[derive(Deserialize)]
pub struct FabricMod {
    #[serde(default, rename = "schemaVersion")]
    schema_version: u32,
    id: String,
    #[serde_as(as = "DefaultOnError")]
    #[serde(default)]
    name: Option<String>,
    version: Option<String>,
    environment: Option<FabricEnvironment>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: Wanted,
    #[serde(default)]
    recommends: Wanted,
    #[serde(default)]
    suggests: Wanted,
    #[serde(default)]
    breaks: Wanted,
    #[serde(default)]
    conflicts: Wanted,
    #[serde(default)]
    jars: Vec<NestedJar>,
}

#[derive(Deserialize)]
struct NestedJar {
    file: String,
}

impl From<FabricMod> for Declared {
    fn from(file: FabricMod) -> Self {
        let dependencies = [
            (file.depends, DependencyKind::Required),
            (file.recommends, DependencyKind::Suggested),
            (file.suggests, DependencyKind::Suggested),
            (file.breaks, DependencyKind::Incompatible),
            (file.conflicts, DependencyKind::Discouraged),
        ];
        let dependencies = dependencies.into_iter().flat_map(|(wanted, kind)| {
            wanted.0.into_iter().map(move |(id, predicates)| {
                let predicates = predicates.into_iter().map(VersionRange::Written);
                let versions = VersionRange::AnyOf(predicates.collect());

                Dependency {
                    met_by_disabled_mods: kind == DependencyKind::Required
                        && file.schema_version < 2,
                    ..Dependency::on(id, kind, versions)
                }
            })
        });
        let provides = file.provides.into_iter();

        let declared = DeclaredMod {
            name: file.name,
            version: file.version,
            provides: provides
                .map(|id| ProvidedMod { id, version: None })
                .collect(),
            dependencies: dependencies.collect(),
            runs_on: file.environment.map_or(Side::Both, Side::from),
            ..declared_mod(Loader::Fabric, file.id)
        };

        Self {
            mods: vec![declared],
            nested_jars: file.jars.into_iter().map(|jar| jar.file).collect(),
        }
    }
}
