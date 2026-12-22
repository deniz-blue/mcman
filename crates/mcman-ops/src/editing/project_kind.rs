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
        match folder.rsplit('/').next().unwrap_or_default() {
            "resourcepacks" => Self::ResourcePack,
            "shaderpacks" => Self::Shader,
            "datapacks" => Self::DataPack,
            "plugins" => Self::Plugin,
            "mods" => Self::Mod,
            _ if loaders
                .iter()
                .any(|loader| loader == "paper" || loader == "spigot") =>
            {
                Self::Plugin
            }
            _ => Self::Mod,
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

    /// The `loader=` a `use modrinth` line needs for the pack's platforms not to filter it out.
    pub fn declared_loader(self) -> Option<&'static str> {
        match self {
            Self::Mod | Self::Plugin => None,
            Self::ResourcePack => Some("minecraft"),
            Self::Shader => Some("iris"),
            Self::DataPack => Some("datapack"),
        }
    }
}
