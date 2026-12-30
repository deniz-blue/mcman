use mcman_types::Side;
use serde::Deserialize;
use serde_with::{serde_as, DefaultOnError};

use super::{declared_mod, Loader};
use crate::{
    Declared, DeclaredMod, Dependency, DependencyKind, ProvidedMod, VersionRange, WantedMod,
};

#[derive(Deserialize)]
pub struct QuiltMod {
    quilt_loader: QuiltLoader,
    #[serde(default)]
    minecraft: Minecraft,
}

#[serde_as]
#[derive(Deserialize, Default)]
struct Minecraft {
    #[serde_as(as = "DefaultOnError")]
    #[serde(default)]
    environment: Environment,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum Environment {
    Client,
    // Quilt's name for the server side.
    #[serde(alias = "server")]
    DedicatedServer,
    #[default]
    #[serde(other)]
    Both,
}

impl From<Environment> for Side {
    fn from(environment: Environment) -> Self {
        match environment {
            Environment::Client => Self::Client,
            Environment::DedicatedServer => Self::Server,
            Environment::Both => Self::Both,
        }
    }
}

#[derive(Deserialize)]
struct QuiltLoader {
    id: String,
    version: Option<String>,
    #[serde(default)]
    metadata: QuiltMetadata,
    #[serde(default)]
    provides: Vec<QuiltDependency>,
    #[serde(default)]
    depends: Vec<References>,
    #[serde(default)]
    breaks: Vec<References>,
    #[serde(default)]
    jars: Vec<String>,
}

#[derive(Deserialize, Default)]
struct QuiltMetadata {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum References {
    AnyOf(Vec<QuiltDependency>),
    One(QuiltDependency),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum QuiltDependency {
    Id(String),
    Detailed {
        id: String,
        #[serde(alias = "version")]
        versions: Option<Versions>,
        #[serde(default)]
        optional: bool,
        unless: Option<Box<References>>,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Versions {
    One(String),
    Listed(Vec<Versions>),
    Any { any: Vec<Versions> },
    All { all: Vec<Versions> },
}

impl From<Versions> for VersionRange {
    fn from(versions: Versions) -> Self {
        let each = |list: Vec<Versions>| list.into_iter().map(VersionRange::from).collect();

        match versions {
            Versions::One(written) => Self::Written(written),
            Versions::Listed(any) | Versions::Any { any } => Self::AnyOf(each(any)),
            Versions::All { all } => Self::AllOf(each(all)),
        }
    }
}

fn without_group(id: String) -> String {
    match id.rsplit_once(':') {
        Some((_, id)) => id.to_owned(),
        None => id,
    }
}

struct Mentioned {
    wanted: WantedMod,
    is_optional: bool,
    unless: Vec<String>,
}

impl QuiltDependency {
    fn mentioned(self) -> Mentioned {
        let (id, versions, is_optional, unless) = match self {
            Self::Id(id) => (id, None, false, None),
            Self::Detailed {
                id,
                versions,
                optional,
                unless,
            } => (id, versions, optional, unless),
        };

        Mentioned {
            wanted: WantedMod {
                id: without_group(id),
                versions: versions.map_or_else(VersionRange::every_version, VersionRange::from),
            },
            is_optional,
            unless: unless.map_or_else(Vec::new, |unless| unless.ids()),
        }
    }
}

impl References {
    fn ids(self) -> Vec<String> {
        let listed = match self {
            Self::AnyOf(listed) => listed,
            Self::One(one) => vec![one],
        };

        listed
            .into_iter()
            .map(|reference| reference.mentioned().wanted.id)
            .collect()
    }

    fn needed(self) -> Dependency {
        let (mentioned, is_optional) = match self {
            Self::One(reference) => {
                let mentioned = reference.mentioned();
                let is_optional = mentioned.is_optional;

                (vec![mentioned], is_optional)
            }
            Self::AnyOf(listed) => (
                listed.into_iter().map(QuiltDependency::mentioned).collect(),
                false,
            ),
        };
        let mut any_of = Vec::new();
        let mut unless = Vec::new();
        for one in mentioned {
            any_of.push(one.wanted);
            unless.extend(one.unless);
        }

        Dependency {
            any_of,
            kind: DependencyKind::required_if(!is_optional),
            side: Side::Both,
            unless,
            met_by_disabled_mods: true,
        }
    }

    fn broken(self) -> Option<Dependency> {
        let Self::One(reference) = self else {
            return None;
        };
        let Mentioned { wanted, unless, .. } = reference.mentioned();

        Some(Dependency {
            unless,
            ..Dependency::on(wanted.id, DependencyKind::Incompatible, wanted.versions)
        })
    }
}

impl From<QuiltMod> for Declared {
    fn from(file: QuiltMod) -> Self {
        let loader = file.quilt_loader;
        let needed = loader.depends.into_iter().map(References::needed);
        let broken = loader.breaks.into_iter().filter_map(References::broken);
        let provides = loader.provides.into_iter().map(|provided| {
            let WantedMod { id, versions } = provided.mentioned().wanted;
            let version = match versions {
                VersionRange::Written(version) => Some(version),
                _ => None,
            };

            ProvidedMod { id, version }
        });

        let declared = DeclaredMod {
            name: loader.metadata.name,
            version: loader.version,
            provides: provides.collect(),
            dependencies: needed.chain(broken).collect(),
            runs_on: file.minecraft.environment.into(),
            ..declared_mod(Loader::Quilt, loader.id)
        };

        Self {
            mods: vec![declared],
            nested_jars: loader.jars,
        }
    }
}
