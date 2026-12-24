use mcman_types::Side;
use serde::Deserialize;

use crate::check::{
    metadata::{DeclaredMods, ModMetadata, Relation, RelationKind},
    version::VersionRule,
};

pub const UNKNOWN_VERSION: &str = "0.0NONE";

#[derive(Default)]
pub struct JarManifest {
    pub implementation_version: Option<String>,
}

#[derive(Deserialize)]
struct ModsToml {
    #[serde(rename = "clientSideOnly", default)]
    client_side_only: bool,
    #[serde(default)]
    mods: Vec<ModTable>,
    #[serde(default)]
    dependencies: toml::Table,
}

#[derive(Deserialize)]
struct ModTable {
    #[serde(rename = "modId")]
    id: String,
    version: Option<String>,
    #[serde(rename = "displayName")]
    name: Option<String>,
}

#[derive(Deserialize)]
struct DependencyTable {
    #[serde(rename = "modId")]
    id: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    mandatory: Option<bool>,
    #[serde(rename = "versionRange")]
    version_range: Option<String>,
    side: Option<String>,
}

pub(super) fn read(text: &str, jar: &JarManifest) -> Result<DeclaredMods, String> {
    let toml: ModsToml = toml::from_str(text).map_err(|error| error.message().to_owned())?;
    let mut declared = DeclaredMods::default();

    for table in toml.mods {
        let version = match table.version.as_deref() {
            Some("${file.jarVersion}") => jar.implementation_version.clone(),
            _ => table.version,
        };
        let version = version.unwrap_or_else(|| UNKNOWN_VERSION.to_owned());
        let mut read = ModMetadata::named(table.id, version);

        read.name = table.name.unwrap_or(read.name);
        if toml.client_side_only {
            read.runs_on = Side::Client;
        }
        if let Some(dependencies) = toml.dependencies.get(&read.id) {
            let dependencies: Vec<DependencyTable> = dependencies
                .clone()
                .try_into()
                .map_err(|error: toml::de::Error| error.message().to_owned())?;
            for dependency in dependencies {
                read.relations.push(relation(dependency)?);
            }
        }
        declared.mods.push(read);
    }

    Ok(declared)
}

fn relation(dependency: DependencyTable) -> Result<Relation, String> {
    let written = dependency.kind.map(|kind| kind.to_ascii_lowercase());
    let kind = match (written.as_deref(), dependency.mandatory) {
        (Some("incompatible"), _) => RelationKind::Breaks,
        (Some("discouraged"), _) => RelationKind::ConflictsWith,
        (Some("optional"), _) | (None, Some(false)) => RelationKind::WorksOnlyWith,
        _ => RelationKind::Requires,
    };
    let versions = match dependency.version_range.as_deref() {
        Some(range) if !range.trim().is_empty() => VersionRule::maven(range)?,
        _ => VersionRule::any(),
    };
    let mut relation = Relation::on(kind, dependency.id, versions);

    relation.side = match dependency.side.as_deref() {
        Some("CLIENT") => Side::Client,
        Some("SERVER") => Side::Server,
        _ => Side::Both,
    };

    Ok(relation)
}
