use std::collections::BTreeMap;

use serde::Deserialize;
use serde_with::{serde_as, DefaultOnNull, OneOrMany};

use super::{declared_mod, Loader};
use crate::{DeclaredMod, Dependency, DependencyKind, ProvidedMod, VersionRange};

/// `plugin.yml`, `paper-plugin.yml` and `bungee.yml`.
#[serde_as]
#[derive(Deserialize)]
pub struct NamedPlugin {
    name: String,
    version: Option<String>,
    #[serde(rename = "api-version")]
    api_version: Option<String>,
    #[serde_as(as = "DefaultOnNull<OneOrMany<_>>")]
    #[serde(default)]
    provides: Vec<String>,
    #[serde_as(as = "DefaultOnNull<OneOrMany<_>>")]
    #[serde(default, alias = "depends")]
    depend: Vec<String>,
    #[serde_as(as = "DefaultOnNull<OneOrMany<_>>")]
    #[serde(default, alias = "softDepends")]
    softdepend: Vec<String>,
    #[serde_as(as = "DefaultOnNull")]
    #[serde(default)]
    dependencies: PaperDependencies,
}

#[serde_as]
#[derive(Deserialize, Default)]
#[serde(default)]
struct PaperDependencies {
    #[serde_as(as = "DefaultOnNull")]
    bootstrap: BTreeMap<String, Option<PaperDependency>>,
    #[serde_as(as = "DefaultOnNull")]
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
        let provides = self.provides.into_iter();

        DeclaredMod {
            name: Some(self.name.clone()),
            version: self.version,
            provides: provides
                .map(|id| ProvidedMod { id, version: None })
                .collect(),
            dependencies: required
                .chain(optional)
                .chain(paper)
                .map(|(id, is_required)| {
                    let kind = DependencyKind::required_if(is_required);

                    Dependency::on(id, kind, VersionRange::every_version())
                })
                .collect(),
            api_version: self.api_version,
            ..declared_mod(loader, self.name)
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
            name: self.name,
            version: self.version,
            dependencies: dependencies.collect(),
            ..declared_mod(loader, self.id)
        }
    }
}

impl From<PluginDependency> for Dependency {
    fn from(entry: PluginDependency) -> Self {
        let kind = DependencyKind::required_if(!entry.optional);
        let written = entry.version.map(VersionRange::Written);
        let versions = written.unwrap_or_else(VersionRange::every_version);

        Dependency::on(entry.id, kind, versions)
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
