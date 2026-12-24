use std::collections::BTreeMap;

use mcman_types::Side;
use serde::Deserialize;

use crate::check::{
    metadata::{DeclaredMods, ModMetadata, ProvidedMod, Relation, RelationKind},
    version::VersionRule,
};

#[derive(Deserialize)]
struct FabricModJson {
    #[serde(rename = "schemaVersion", default)]
    schema_version: u32,
    id: String,
    name: Option<String>,
    version: String,
    environment: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    depends: BTreeMap<String, Versions>,
    #[serde(default)]
    breaks: BTreeMap<String, Versions>,
    #[serde(default)]
    conflicts: BTreeMap<String, Versions>,
    #[serde(default)]
    jars: Vec<NestedJar>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Versions {
    One(String),
    Any(Vec<String>),
}

#[derive(Deserialize)]
struct NestedJar {
    file: String,
}

pub(super) fn read(text: &str) -> Result<DeclaredMods, String> {
    let json: FabricModJson = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let relations = [
        (RelationKind::Requires, json.depends),
        (RelationKind::Breaks, json.breaks),
        (RelationKind::ConflictsWith, json.conflicts),
    ];
    let mut read = ModMetadata::named(json.id, json.version);

    read.name = json.name.unwrap_or(read.name);
    read.runs_on = match json.environment.as_deref() {
        Some("client") => Side::Client,
        Some("server") => Side::Server,
        _ => Side::Both,
    };
    read.provides = json
        .provides
        .into_iter()
        .map(|id| ProvidedMod {
            id,
            version: read.version.clone(),
        })
        .collect();

    for (kind, wanted) in relations {
        for (id, versions) in wanted {
            let versions = match versions {
                Versions::One(predicate) => vec![predicate],
                Versions::Any(predicates) => predicates,
            };
            let rule = VersionRule::fabric(&versions)?;
            let mut relation = Relation::on(kind, id, rule);
            relation.met_by_disabled_mods =
                kind == RelationKind::Requires && json.schema_version < 2;
            read.relations.push(relation);
        }
    }

    Ok(DeclaredMods {
        mods: vec![read],
        nested_jars: json.jars.into_iter().map(|jar| jar.file).collect(),
    })
}
