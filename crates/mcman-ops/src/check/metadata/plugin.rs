use std::collections::BTreeMap;

use serde::{de::DeserializeOwned, Deserialize};

use crate::check::{
    metadata::{DeclaredMods, ModMetadata, ProvidedMod, Relation, RelationKind},
    version::VersionRule,
};

#[derive(Deserialize)]
struct BukkitYml {
    name: String,
    version: Option<String>,
    #[serde(rename = "api-version")]
    api_version: Option<String>,
    depend: Option<Vec<String>>,
    provides: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct PaperYml {
    name: String,
    version: Option<String>,
    #[serde(rename = "api-version")]
    api_version: Option<String>,
    provides: Option<Vec<String>>,
    dependencies: Option<PaperDependencies>,
}

#[derive(Deserialize)]
struct PaperDependencies {
    server: Option<BTreeMap<String, Option<PaperDependency>>>,
    bootstrap: Option<BTreeMap<String, Option<PaperDependency>>>,
}

#[derive(Deserialize)]
struct PaperDependency {
    required: Option<bool>,
}

#[derive(Deserialize)]
struct BungeeYml {
    name: String,
    version: Option<String>,
    depends: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct VelocityJson {
    id: String,
    name: Option<String>,
    version: Option<String>,
    #[serde(default)]
    dependencies: Vec<VelocityDependency>,
}

#[derive(Deserialize)]
struct VelocityDependency {
    id: String,
    #[serde(default)]
    optional: bool,
}

pub(super) fn read_bukkit(text: &str) -> Result<DeclaredMods, String> {
    let yml: BukkitYml = yaml(text)?;
    let mut plugin = plugin(yml.name, yml.version, yml.depend.unwrap_or_default());

    plugin.api_version = yml.api_version;
    provide(&mut plugin, yml.provides.unwrap_or_default());

    Ok(declared(plugin))
}

pub(super) fn read_paper(text: &str) -> Result<DeclaredMods, String> {
    let yml: PaperYml = yaml(text)?;
    let required = yml
        .dependencies
        .into_iter()
        .flat_map(|dependencies| [dependencies.server, dependencies.bootstrap])
        .flatten()
        .flatten()
        .filter(|(_, dependency)| {
            dependency
                .as_ref()
                .and_then(|dependency| dependency.required)
                .unwrap_or(true)
        })
        .map(|(name, _)| name)
        .collect();
    let mut plugin = plugin(yml.name, yml.version, required);

    plugin.api_version = yml.api_version;
    provide(&mut plugin, yml.provides.unwrap_or_default());

    Ok(declared(plugin))
}

pub(super) fn read_bungee(text: &str) -> Result<DeclaredMods, String> {
    let yml: BungeeYml = yaml(text)?;

    Ok(declared(plugin(
        yml.name,
        yml.version,
        yml.depends.unwrap_or_default(),
    )))
}

pub(super) fn read_velocity(text: &str) -> Result<DeclaredMods, String> {
    let json: VelocityJson = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let required = json
        .dependencies
        .into_iter()
        .filter(|dependency| !dependency.optional)
        .map(|dependency| dependency.id)
        .collect();
    let mut read = plugin(json.id, json.version, required);

    read.name = json.name.unwrap_or(read.name);

    Ok(declared(read))
}

fn yaml<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_saphyr::from_str(text).map_err(|error| {
        let message = error.to_string();
        message.lines().next().unwrap_or_default().to_owned()
    })
}

fn plugin(name: String, version: Option<String>, required: Vec<String>) -> ModMetadata {
    let mut plugin = ModMetadata::named(name, version.unwrap_or_default());
    plugin.relations = required
        .into_iter()
        .map(|id| Relation::on(RelationKind::Requires, id, VersionRule::any()))
        .collect();

    plugin
}

fn provide(plugin: &mut ModMetadata, ids: Vec<String>) {
    plugin.provides = ids
        .into_iter()
        .map(|id| ProvidedMod {
            id,
            version: plugin.version.clone(),
        })
        .collect();
}

fn declared(plugin: ModMetadata) -> DeclaredMods {
    DeclaredMods {
        mods: vec![plugin],
        nested_jars: Vec::new(),
    }
}
