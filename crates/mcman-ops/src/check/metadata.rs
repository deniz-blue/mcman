use mcman_jar::{DeclaredMod, Dependency, DependencyKind, MetadataFile};
use mcman_types::Side;

use crate::check::version::VersionRule;

pub const UNKNOWN_VERSION: &str = "0.0NONE";

#[derive(Clone, Debug)]
pub struct ModMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
    pub provides: Vec<ProvidedMod>,
    pub relations: Vec<Relation>,
    pub runs_on: Side,
    pub api_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvidedMod {
    pub id: String,
    pub version: String,
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub kind: DependencyKind,
    pub any_of: Vec<WantedMod>,
    pub side: Side,
    pub unless: Vec<String>,
    pub met_by_disabled_mods: bool,
}

#[derive(Clone, Debug)]
pub struct WantedMod {
    pub id: String,
    pub versions: VersionRule,
}

impl ModMetadata {
    pub fn declared_in(file: MetadataFile, declared: &DeclaredMod) -> Result<Self, String> {
        let is_a_forge_file = matches!(
            file,
            MetadataFile::NeoForgeModsToml | MetadataFile::ForgeModsToml
        );
        let version = declared
            .version
            .clone()
            .unwrap_or_else(|| match is_a_forge_file {
                true => UNKNOWN_VERSION.to_owned(),
                false => String::new(),
            });
        let provides = declared.provides.iter().map(|provided| ProvidedMod {
            id: provided.id.clone(),
            version: provided.version.clone().unwrap_or_else(|| version.clone()),
        });
        let relations = declared
            .dependencies
            .iter()
            .filter(|dependency| dependency.kind != DependencyKind::Suggested)
            .map(|dependency| Relation::declared_in(file, dependency))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self {
            id: declared.id.clone(),
            name: declared.name.clone().unwrap_or_else(|| declared.id.clone()),
            provides: provides.collect(),
            version,
            relations,
            runs_on: declared.runs_on,
            api_version: declared.api_version.clone(),
        })
    }
}

impl Relation {
    fn declared_in(file: MetadataFile, dependency: &Dependency) -> Result<Self, String> {
        let any_of = dependency
            .any_of
            .iter()
            .map(|wanted| {
                Ok(WantedMod {
                    id: wanted.id.clone(),
                    versions: VersionRule::written_in(file, &wanted.versions)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        Ok(Self {
            kind: dependency.kind,
            any_of,
            side: dependency.side,
            unless: dependency.unless.clone(),
            met_by_disabled_mods: dependency.met_by_disabled_mods,
        })
    }
}
