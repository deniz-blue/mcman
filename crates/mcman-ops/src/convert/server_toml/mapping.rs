use mcman_io::relative_path::RelativePath;
use mcman_kdl::KdlNode;
use mcman_model::{
    addons::AddonMeta,
    platform::{Platform, PlatformKind},
};
use mcman_types::Side;
use miette::{Report, Result};

use super::format::{Download, Jar, ServerToml, Software};
use crate::project::{ManifestEntry, NewManifest};

impl TryFrom<ServerToml> for NewManifest {
    type Error = Report;

    fn try_from(toml: ServerToml) -> Result<Self> {
        let minecraft: Option<String> = toml.mc_version.into();
        let jar = toml.jar.into_server_jar(minecraft.as_deref())?;
        let datapacks = toml.worlds.into_iter().flat_map(|(name, world)| {
            let directory = format!("{name}/datapacks");

            world
                .datapacks
                .into_iter()
                .map(move |datapack| datapack.into_entry(&directory, Side::Both))
        });
        let mods = toml.mods.into_iter();
        let plugins = toml.plugins.into_iter();
        let mut entries: Vec<ManifestEntry> = mods
            .map(|download| download.into_entry("mods", Side::Both))
            .chain(toml.clientsidemods.into_iter().map(TryInto::try_into))
            .chain(plugins.map(|download| download.into_entry("plugins", Side::Both)))
            .chain(datapacks)
            .collect::<Result<_>>()?;
        entries.extend(jar.source.map(|source| ManifestEntry {
            directory: RelativePath::root(),
            side: Side::Server,
            meta: AddonMeta::default(),
            source,
        }));

        let mut meta = KdlNode::new("meta");
        if !toml.name.is_empty() {
            meta.push(("name", toml.name.as_str()));
        }
        let mut platforms = vec![Platform {
            version: minecraft,
            ..Platform::unpinned(PlatformKind::Minecraft)
        }];
        if jar.platform.kind != PlatformKind::Minecraft {
            platforms.push(jar.platform);
        }

        Ok(Self {
            meta,
            platforms,
            entries,
            loose_files: Vec::new(),
            target: Self::target("server", "./server", "server"),
        })
    }
}

impl ServerToml {
    pub fn unmapped_fields(&self) -> Vec<String> {
        let mods = self.mods.iter();
        let mods = mods.chain(self.clientsidemods.iter().map(|client| &client.download));
        let plugins = self.plugins.iter();
        let downloads = mods
            .filter_map(|download| download.unmapped_field("mods"))
            .chain(plugins.filter_map(|download| download.unmapped_field("plugins")));
        let worlds = self.worlds.iter().flat_map(|(name, world)| {
            let fields = world.unmapped.keys();

            fields.map(move |field| format!("worlds.{name}.{field}"))
        });

        self.unmapped
            .keys()
            .cloned()
            .chain(self.jar.unmapped_field())
            .chain(downloads)
            .chain(worlds)
            .collect()
    }
}

impl Jar {
    fn unmapped_field(&self) -> Option<String> {
        match self {
            Self::Software(Software::Quilt { .. }) => Some("jar.type = quilt".to_owned()),
            Self::Software(Software::BuildTools { args: Some(_), .. }) => Some("jar.args".into()),
            Self::Software(_) => None,
            Self::Download(download) => download.unmapped_field("jar"),
        }
    }
}

impl Download {
    fn unmapped_field(&self, list: &str) -> Option<String> {
        let Self::Maven(maven) = self else {
            return None;
        };
        let usual = ["artifact", "${artifact}-${version}"];
        let name = maven.filename.as_deref()?;

        (!usual.contains(&name) && maven.classifier().is_none())
            .then(|| format!("{list}.{}.filename", maven.artifact))
    }
}
