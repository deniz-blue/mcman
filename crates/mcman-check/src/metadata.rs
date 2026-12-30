use mcman_jar::{DeclaredMod, Dependency, DependencyKind, MetadataFile};
use mcman_types::Side;

use crate::version::VersionRule;

pub const UNKNOWN_VERSION: &str = "0.0NONE";

#[derive(Clone, Debug)]
pub struct ModMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
    pub provides: Vec<ProvidedModVersion>,
    pub relations: Vec<Relation>,
    pub runs_on: Side,
    pub api_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvidedModVersion {
    pub id: String,
    pub version: String,
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub kind: DependencyKind,
    pub any_of: Vec<ModRequirement>,
    pub side: Side,
    pub unless: Vec<String>,
    pub met_by_disabled_mods: bool,
}

#[derive(Clone, Debug)]
pub struct ModRequirement {
    pub id: String,
    pub versions: VersionRule,
}

impl ModMetadata {
    pub fn parse(file: MetadataFile, declared: &DeclaredMod) -> Result<Self, String> {
        let is_a_forge_file = matches!(
            file,
            MetadataFile::NeoForgeModsToml | MetadataFile::ForgeModsToml
        );
        let version = declared.version.clone().unwrap_or_else(|| {
            if is_a_forge_file {
                UNKNOWN_VERSION.to_owned()
            } else {
                String::new()
            }
        });
        let provides = declared.provides.iter().map(|provided| ProvidedModVersion {
            id: provided.id.clone(),
            version: provided.version.clone().unwrap_or_else(|| version.clone()),
        });
        let relations = declared
            .dependencies
            .iter()
            .filter(|dependency| dependency.kind != DependencyKind::Suggested)
            .map(|dependency| Relation::parse(file, dependency))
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
    fn parse(file: MetadataFile, dependency: &Dependency) -> Result<Self, String> {
        let any_of = dependency
            .any_of
            .iter()
            .map(|wanted| {
                Ok(ModRequirement {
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
