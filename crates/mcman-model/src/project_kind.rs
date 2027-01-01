use crate::addons::AddonKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectKind {
    Mod,
    Plugin,
    ResourcePack,
    Shader,
    DataPack,
}

impl ProjectKind {
    pub const ALL: [Self; 5] = [
        Self::Mod,
        Self::Plugin,
        Self::ResourcePack,
        Self::Shader,
        Self::DataPack,
    ];

    pub fn named_by_folder(folder: &str) -> Option<Self> {
        folder
            .rsplit('/')
            .find_map(|segment| Self::ALL.into_iter().find(|kind| kind.folder() == segment))
    }

    // Sponge loads plugins from `mods/` before API 8 and from `plugins/` since, so it is neither.
    pub fn of_loader(loader: &str) -> Option<Self> {
        match loader {
            "fabric" | "quilt" | "neoforge" | "forge" => Some(Self::Mod),
            "bukkit" | "spigot" | "paper" | "purpur" | "folia" | "velocity" | "bungeecord"
            | "bungee" | "waterfall" => Some(Self::Plugin),
            _ => None,
        }
    }

    pub fn in_folder(folder: &str, loaders: &[String]) -> Self {
        let serves_plugins = loaders
            .iter()
            .any(|loader| Self::of_loader(loader) == Some(Self::Plugin));

        Self::named_by_folder(folder).unwrap_or(if serves_plugins {
            Self::Plugin
        } else {
            Self::Mod
        })
    }

    pub fn own_loaders(self, declared: &[String]) -> Vec<String> {
        declared
            .iter()
            .filter(|loader| Self::of_loader(loader) == Some(self))
            .cloned()
            .collect()
    }

    pub fn install_folder(self, source: AddonKind) -> &'static str {
        match source {
            AddonKind::File
            | AddonKind::Folder
            | AddonKind::PaperMc
            | AddonKind::Fabric
            | AddonKind::NeoForge
            | AddonKind::Forge => "",
            AddonKind::Hangar | AddonKind::Spigot => Self::Plugin.folder(),
            _ => self.folder(),
        }
    }

    pub fn folder(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::Plugin => "plugins",
            Self::ResourcePack => "resourcepacks",
            Self::Shader => "shaderpacks",
            Self::DataPack => "datapacks",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Plugin => "plugin",
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
            Self::DataPack => "datapack",
        }
    }

    pub fn loaders(self, pack: &[String]) -> Vec<String> {
        let fixed: &[&str] = match self {
            Self::Mod | Self::Plugin => {
                let own = self.own_loaders(pack);

                return if own.is_empty() { pack.to_vec() } else { own };
            }
            Self::ResourcePack => &["minecraft"],
            Self::Shader => &["iris", "optifine", "canvas", "vanilla"],
            Self::DataPack => &["datapack"],
        };

        fixed.iter().map(|loader| (*loader).to_owned()).collect()
    }

    pub fn declared_loader(self) -> Option<&'static str> {
        match self {
            Self::Mod | Self::Plugin => None,
            Self::ResourcePack => Some("minecraft"),
            Self::Shader => Some("iris"),
            Self::DataPack => Some("datapack"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ProjectKind;

    #[test]
    fn every_plugin_loader_makes_an_unnamed_folder_hold_plugins() {
        for loader in ["bukkit", "folia", "velocity", "bungeecord", "paper"] {
            let loaders = [loader.to_owned()];

            assert_eq!(
                ProjectKind::in_folder("config", &loaders),
                ProjectKind::Plugin,
                "{loader}"
            );
        }
    }
}
