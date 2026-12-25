mod fabric;
mod forge;
mod plugins;
mod quilt;

use std::fmt;

use mcman_types::Side;

use crate::{
    syntax::{self, SyntaxError},
    DeclaredMod, Dependency, DependencyKind,
};

type ReadMods = fn(&str, Option<&str>) -> Result<Vec<DeclaredMod>, SyntaxError>;

pub const METADATA_FILES: [(&str, ReadMods); 10] = [
    ("META-INF/neoforge.mods.toml", |text, jar_version| {
        Ok(syntax::toml::<forge::ModsToml>(text)?.mods(Loader::NeoForge, jar_version))
    }),
    ("META-INF/mods.toml", |text, jar_version| {
        let file = syntax::toml::<forge::ModsToml>(text)?;
        let loader = file.loader();
        Ok(file.mods(loader, jar_version))
    }),
    ("mcmod.info", |text, _| {
        Ok(syntax::json::<forge::McmodInfo>(text)?.into())
    }),
    ("fabric.mod.json", |text, _| {
        Ok(vec![syntax::json::<fabric::FabricMod>(text)?.into()])
    }),
    ("quilt.mod.json", |text, _| {
        Ok(vec![syntax::json::<quilt::QuiltMod>(text)?.into()])
    }),
    ("paper-plugin.yml", |text, _| {
        Ok(vec![
            syntax::yaml::<plugins::NamedPlugin>(text)?.declared(Loader::Paper)
        ])
    }),
    ("plugin.yml", |text, _| {
        Ok(vec![
            syntax::yaml::<plugins::NamedPlugin>(text)?.declared(Loader::Bukkit)
        ])
    }),
    ("bungee.yml", |text, _| {
        Ok(vec![
            syntax::yaml::<plugins::NamedPlugin>(text)?.declared(Loader::BungeeCord)
        ])
    }),
    ("velocity-plugin.json", |text, _| {
        Ok(vec![
            syntax::json::<plugins::IdentifiedPlugin>(text)?.declared(Loader::Velocity)
        ])
    }),
    ("META-INF/sponge_plugins.json", |text, _| {
        Ok(syntax::json::<plugins::SpongePlugins>(text)?.declared())
    }),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Loader {
    NeoForge,
    Forge,
    Fabric,
    Quilt,
    Paper,
    Bukkit,
    BungeeCord,
    Velocity,
    Sponge,
}

impl Loader {
    pub const fn name(self) -> &'static str {
        match self {
            Self::NeoForge => "neoforge",
            Self::Forge => "forge",
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::Paper => "paper",
            Self::Bukkit => "bukkit",
            Self::BungeeCord => "bungeecord",
            Self::Velocity => "velocity",
            Self::Sponge => "sponge",
        }
    }
}

impl fmt::Display for Loader {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

fn dependency(id: String, kind: DependencyKind, version_ranges: Vec<String>) -> Dependency {
    Dependency {
        id,
        kind,
        version_ranges,
        side: Side::Both,
    }
}
