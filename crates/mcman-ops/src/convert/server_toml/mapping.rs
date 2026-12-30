use mcman_model::manifest::TargetMeta;

use super::format::{Addons, ServerToml, Software, TomlDownload, TomlJar};

impl From<&ServerToml> for TargetMeta {
    fn from(toml: &ServerToml) -> Self {
        Some(&toml.name)
            .filter(|name| !name.is_empty())
            .map(|name| ("name".to_owned(), name.clone()))
            .into_iter()
            .collect()
    }
}

impl ServerToml {
    pub fn unmapped_fields(&self) -> Vec<String> {
        self.unmapped
            .keys()
            .cloned()
            .chain(self.jar.unmapped_field())
            .chain(self.addons.unmapped_fields())
            .collect()
    }
}

impl Addons {
    fn unmapped_fields(&self) -> impl Iterator<Item = String> + '_ {
        let clientside = self.clientsidemods.iter().map(|client| &client.download);
        let mods = self.mods.iter().chain(clientside);
        let mods = mods.filter_map(|download| download.unmapped_filename("mods"));
        let plugins = self.plugins.iter();
        let plugins = plugins.filter_map(|download| download.unmapped_filename("plugins"));
        let worlds = self.worlds.iter().flat_map(|(name, world)| {
            let fields = world.unmapped.keys();

            fields.map(move |field| format!("worlds.{name}.{field}"))
        });

        mods.chain(plugins).chain(worlds)
    }
}

impl TomlJar {
    fn unmapped_field(&self) -> Option<String> {
        match self {
            Self::Software(Software::Quilt { .. }) => Some("jar.type".to_owned()),
            Self::Software(Software::BuildTools { args: Some(_), .. }) => Some("jar.args".into()),
            Self::Software(_) => None,
            Self::Download(download) => download.unmapped_filename("jar"),
        }
    }
}

impl TomlDownload {
    fn unmapped_filename(&self, list: &str) -> Option<String> {
        let Self::Maven(maven) = self else {
            return None;
        };
        let usual = ["artifact", "${artifact}-${version}"];
        let name = maven.filename.as_deref()?;

        (!usual.contains(&name) && maven.classifier().is_none())
            .then(|| format!("{list}.{}.filename", maven.artifact))
    }
}
