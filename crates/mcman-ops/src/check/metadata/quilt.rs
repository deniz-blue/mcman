use mcman_types::Side;
use serde_json::Value;

use crate::check::{
    metadata::{DeclaredMods, ModMetadata, ProvidedMod, Relation, RelationKind, WantedMod},
    version::VersionRule,
};

pub(super) fn read(text: &str) -> Result<DeclaredMods, String> {
    let json: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let loader = &json["quilt_loader"];
    let required = |field: &str| {
        loader[field]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("`quilt_loader.{field}` is missing"))
    };
    let mut read = ModMetadata::named(required("id")?, required("version")?);

    if let Some(name) = loader["metadata"]["name"].as_str() {
        read.name = name.to_owned();
    }
    read.runs_on = match json["minecraft"]["environment"].as_str() {
        Some("client") => Side::Client,
        Some("dedicated_server") => Side::Server,
        _ => Side::Both,
    };
    read.provides = entries(&loader["provides"])
        .filter_map(|provided| {
            let id = provided.as_str().or_else(|| provided["id"].as_str())?;

            Some(ProvidedMod {
                id: without_group(id),
                version: provided["version"]
                    .as_str()
                    .unwrap_or(&read.version)
                    .to_owned(),
            })
        })
        .collect();

    for depended in entries(&loader["depends"]) {
        let alternatives = match depended.as_array() {
            Some(alternatives) => alternatives.iter().collect(),
            None => vec![depended],
        };
        let is_optional = depended["optional"].as_bool() == Some(true);
        let kind = match is_optional {
            true => RelationKind::WorksOnlyWith,
            false => RelationKind::Requires,
        };
        let any_of = alternatives
            .iter()
            .map(|alternative| wanted(alternative))
            .collect::<Result<Vec<_>, _>>()?;
        let unless = alternatives
            .iter()
            .flat_map(|alternative| unless_ids(&alternative["unless"]))
            .collect();

        read.relations.push(Relation {
            kind,
            any_of,
            side: Side::Both,
            unless,
            met_by_disabled_mods: true,
        });
    }

    for broken in entries(&loader["breaks"]).filter(|broken| !broken.is_array()) {
        let WantedMod { id, versions } = wanted(broken)?;
        let mut relation = Relation::on(RelationKind::Breaks, id, versions);
        relation.unless = unless_ids(&broken["unless"]).collect();
        read.relations.push(relation);
    }

    let nested_jars = entries(&loader["jars"])
        .filter_map(|jar| jar.as_str().map(str::to_owned))
        .collect();

    Ok(DeclaredMods {
        mods: vec![read],
        nested_jars,
    })
}

fn entries(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

fn wanted(dependency: &Value) -> Result<WantedMod, String> {
    let id = dependency
        .as_str()
        .or_else(|| dependency["id"].as_str())
        .ok_or("a dependency has no `id`")?;
    let versions = dependency
        .get("versions")
        .or_else(|| dependency.get("version"));

    Ok(WantedMod {
        id: without_group(id),
        versions: match versions {
            Some(versions) => VersionRule::quilt(versions)?,
            None => VersionRule::any(),
        },
    })
}

fn unless_ids(unless: &Value) -> impl Iterator<Item = String> + '_ {
    let listed = match unless {
        Value::Array(listed) => listed.iter().collect(),
        Value::Null => Vec::new(),
        single => vec![single],
    };

    listed
        .into_iter()
        .filter_map(|entry| entry.as_str().or_else(|| entry["id"].as_str()))
        .map(without_group)
}

fn without_group(id: &str) -> String {
    id.rsplit(':').next().unwrap_or(id).to_owned()
}
