use std::collections::BTreeMap;

use serde::Deserialize;
use serde_with::{serde_as, OneOrMany};

use super::{dependency, Loader};
use crate::{DeclaredMod, Dependency, DependencyKind};

/// `plugin.yml`, `paper-plugin.yml` and `bungee.yml`.
#[serde_as]
#[derive(Deserialize)]
pub struct NamedPlugin {
    name: String,
    version: Option<String>,
    #[serde_as(as = "OneOrMany<_>")]
    #[serde(default)]
    provides: Vec<String>,
    #[serde_as(as = "OneOrMany<_>")]
    #[serde(default, alias = "depends")]
    depend: Vec<String>,
    #[serde_as(as = "OneOrMany<_>")]
    #[serde(default, alias = "softDepends")]
    softdepend: Vec<String>,
    #[serde(default)]
    dependencies: PaperDependencies,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PaperDependencies {
    bootstrap: BTreeMap<String, Option<PaperDependency>>,
    server: BTreeMap<String, Option<PaperDependency>>,
}

#[derive(Deserialize)]
struct PaperDependency {
    required: Option<bool>,
}

impl NamedPlugin {
    pub fn declared(self, loader: Loader) -> DeclaredMod {
        let PaperDependencies { bootstrap, server } = self.dependencies;
        let required = self.depend.into_iter().map(|id| (id, true));
        let optional = self.softdepend.into_iter().map(|id| (id, false));
        let paper = bootstrap.into_iter().chain(server).map(|(id, options)| {
            let is_required = options.and_then(|options| options.required);
            (id, is_required.unwrap_or(true))
        });

        DeclaredMod {
            loader,
            name: Some(self.name.clone()),
            id: self.name,
            version: self.version,
            provides: self.provides,
            dependencies: required
                .chain(optional)
                .chain(paper)
                .map(|(id, is_required)| {
                    dependency(id, DependencyKind::required_if(is_required), Vec::new())
                })
                .collect(),
        }
    }
}

/// `velocity-plugin.json`, and each plugin in `sponge_plugins.json`.
#[derive(Deserialize)]
pub struct IdentifiedPlugin {
    id: String,
    name: Option<String>,
    version: Option<String>,
    #[serde(default)]
    dependencies: Vec<PluginDependency>,
}

#[derive(Deserialize)]
struct PluginDependency {
    id: String,
    version: Option<String>,
    #[serde(default)]
    optional: bool,
}

impl IdentifiedPlugin {
    pub fn declared(self, loader: Loader) -> DeclaredMod {
        let dependencies = self.dependencies.into_iter().map(Dependency::from);

        DeclaredMod {
            loader,
            id: self.id,
            name: self.name,
            version: self.version,
            provides: Vec::new(),
            dependencies: dependencies.collect(),
        }
    }
}

impl From<PluginDependency> for Dependency {
    fn from(entry: PluginDependency) -> Self {
        let kind = DependencyKind::required_if(!entry.optional);

        dependency(entry.id, kind, entry.version.into_iter().collect())
    }
}

#[derive(Deserialize)]
pub struct SpongePlugins {
    #[serde(default)]
    global: SpongeShared,
    plugins: Vec<IdentifiedPlugin>,
}

#[derive(Deserialize, Default)]
struct SpongeShared {
    version: Option<String>,
}

impl SpongePlugins {
    pub fn declared(self) -> Vec<DeclaredMod> {
        let plugins = self.plugins.into_iter().map(|plugin| {
            let mut declared = plugin.declared(Loader::Sponge);
            declared.version = declared.version.or_else(|| self.global.version.clone());
            declared
        });

        plugins.collect()
    }
}
