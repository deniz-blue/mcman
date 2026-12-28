use strum::EnumString;

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumString)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
#[strum(serialize_all = "lowercase")]
pub enum ModLoader {
    Fabric,
    Forge,
    #[cfg_attr(feature = "clap", value(name = "neoforge"))]
    NeoForge,
    Quilt,
}

impl ModLoader {
    pub const ALL: [Self; 4] = [Self::NeoForge, Self::Forge, Self::Fabric, Self::Quilt];

    pub fn title(self) -> &'static str {
        match self {
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
        }
    }
}
