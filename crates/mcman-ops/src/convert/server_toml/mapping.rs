use mcman_kdl::KdlNode;
use miette::{Report, Result};

use super::format::{Addons, Download, Jar, ServerToml, Software};
use crate::project::NewManifest;

impl TryFrom<ServerToml> for NewManifest {
    type Error = Report;

    fn try_from(toml: ServerToml) -> Result<Self> {
        let meta = toml.meta_node();
        let minecraft: Option<String> = toml.mc_version.into();
        let jar = toml.jar.into_server_jar(minecraft.as_deref())?;
        let (platforms, server_jar) = jar.into_platforms_and_entry(minecraft);
        let addons = toml.addons.into_entries()?;

        Ok(Self {
            meta,
            platforms,
            entries: addons.into_iter().chain(server_jar).collect(),
            loose_files: Vec::new(),
            target: Self::target("server", "./server", "server"),
        })
    }
}

impl ServerToml {
    fn meta_node(&self) -> KdlNode {
        let mut meta = KdlNode::new("meta");
        if !self.name.is_empty() {
            meta.push(("name", self.name.as_str()));
        }

        meta
    }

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

impl Jar {
    fn unmapped_field(&self) -> Option<String> {
        match self {
            Self::Software(Software::Quilt { .. }) => Some("jar.type".to_owned()),
            Self::Software(Software::BuildTools { args: Some(_), .. }) => Some("jar.args".into()),
            Self::Software(_) => None,
            Self::Download(download) => download.unmapped_filename("jar"),
        }
    }
}

impl Download {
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
