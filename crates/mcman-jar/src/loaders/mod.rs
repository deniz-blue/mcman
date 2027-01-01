mod fabric;
mod forge;
mod plugins;
mod quilt;

use std::fmt;

use mcman_model::platform::PlatformKind;
use mcman_types::Side;

use crate::{
    syntax::{self, SyntaxError},
    Declared, DeclaredMod,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataFile {
    NeoForgeModsToml,
    ForgeModsToml,
    McmodInfo,
    FabricModJson,
    QuiltModJson,
    PaperPluginYml,
    PluginYml,
    BungeeYml,
    VelocityPluginJson,
    SpongePluginsJson,
}

impl MetadataFile {
    pub const ALL: [MetadataFile; 10] = [
        Self::NeoForgeModsToml,
        Self::ForgeModsToml,
        Self::McmodInfo,
        Self::FabricModJson,
        Self::QuiltModJson,
        Self::PaperPluginYml,
        Self::PluginYml,
        Self::BungeeYml,
        Self::VelocityPluginJson,
        Self::SpongePluginsJson,
    ];

    pub const fn path(self) -> &'static str {
        match self {
            Self::NeoForgeModsToml => "META-INF/neoforge.mods.toml",
            Self::ForgeModsToml => "META-INF/mods.toml",
            Self::McmodInfo => "mcmod.info",
            Self::FabricModJson => "fabric.mod.json",
            Self::QuiltModJson => "quilt.mod.json",
            Self::PaperPluginYml => "paper-plugin.yml",
            Self::PluginYml => "plugin.yml",
            Self::BungeeYml => "bungee.yml",
            Self::VelocityPluginJson => "velocity-plugin.json",
            Self::SpongePluginsJson => "META-INF/sponge_plugins.json",
        }
    }

    pub const fn made_for(self) -> &'static str {
        match self {
            Self::NeoForgeModsToml => "NeoForge",
            Self::ForgeModsToml | Self::McmodInfo => "Forge",
            Self::FabricModJson => "Fabric",
            Self::QuiltModJson => "Quilt",
            Self::PaperPluginYml => "Paper",
            Self::PluginYml => "Bukkit servers",
            Self::BungeeYml => "BungeeCord",
            Self::VelocityPluginJson => "Velocity",
            Self::SpongePluginsJson => "Sponge",
        }
    }

    pub(crate) fn read(
        self,
        text: &str,
        jar_version: Option<&str>,
    ) -> Result<Declared, SyntaxError> {
        let plugin = |loader| -> Result<Declared, SyntaxError> {
            let plugin = syntax::yaml::<plugins::NamedPlugin>(text)?;

            Ok(only(plugin.declared(loader)))
        };

        let mut declared = match self {
            Self::NeoForgeModsToml => {
                let file = syntax::toml::<forge::ModsToml>(text)?;
                listed(file.mods(Loader::NeoForge, jar_version))
            }
            Self::ForgeModsToml => {
                let file = syntax::toml::<forge::ModsToml>(text)?;
                let loader = file.loader();
                listed(file.mods(loader, jar_version))
            }
            Self::McmodInfo => listed(syntax::json::<forge::McmodInfo>(text)?.into()),
            Self::FabricModJson => syntax::json::<fabric::FabricMod>(text)?.into(),
            Self::QuiltModJson => syntax::json::<quilt::QuiltMod>(text)?.into(),
            Self::PaperPluginYml => plugin(Loader::Paper)?,
            Self::PluginYml => plugin(Loader::Bukkit)?,
            Self::BungeeYml => plugin(Loader::BungeeCord)?,
            Self::VelocityPluginJson => {
                let file = syntax::json::<plugins::IdentifiedPlugin>(text)?;
                only(file.declared(Loader::Velocity))
            }
            Self::SpongePluginsJson => {
                listed(syntax::json::<plugins::SpongePlugins>(text)?.declared())
            }
        };
        for found in &mut declared.mods {
            found.drop_unfilled_placeholders();
        }

        Ok(declared)
    }
}

fn listed(mods: Vec<DeclaredMod>) -> Declared {
    Declared {
        mods,
        nested_jars: Vec::new(),
    }
}

fn only(declared: DeclaredMod) -> Declared {
    listed(vec![declared])
}

fn declared_mod(loader: Loader, id: String) -> DeclaredMod {
    DeclaredMod {
        loader,
        id,
        name: None,
        version: None,
        provides: Vec::new(),
        dependencies: Vec::new(),
        runs_on: Side::Both,
        api_version: None,
    }
}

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
    pub const fn platform(self) -> PlatformKind {
        match self {
            Self::NeoForge => PlatformKind::NeoForge,
            Self::Forge => PlatformKind::Forge,
            Self::Fabric => PlatformKind::Fabric,
            Self::Quilt => PlatformKind::Quilt,
            Self::Paper => PlatformKind::Paper,
            Self::Bukkit => PlatformKind::Bukkit,
            Self::BungeeCord => PlatformKind::BungeeCord,
            Self::Velocity => PlatformKind::Velocity,
            Self::Sponge => PlatformKind::Sponge,
        }
    }

    pub const fn name(self) -> &'static str {
        self.platform().type_name()
    }
}

impl fmt::Display for Loader {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
