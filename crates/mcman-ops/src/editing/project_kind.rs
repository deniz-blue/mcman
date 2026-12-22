#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectKind {
    Mod,
    Plugin,
    ResourcePack,
    Shader,
    DataPack,
}

impl ProjectKind {
    pub fn in_folder(folder: &str, loaders: &[String]) -> Self {
        let named = folder.rsplit('/').find_map(|segment| {
            [
                Self::Mod,
                Self::Plugin,
                Self::ResourcePack,
                Self::Shader,
                Self::DataPack,
            ]
            .into_iter()
            .find(|kind| kind.folder() == segment)
        });
        let serves_plugins = loaders
            .iter()
            .any(|loader| loader == "paper" || loader == "spigot");

        named.unwrap_or(match serves_plugins {
            true => Self::Plugin,
            false => Self::Mod,
        })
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
            Self::Mod | Self::Plugin => return pack.to_vec(),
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
