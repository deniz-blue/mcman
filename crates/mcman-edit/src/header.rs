use std::collections::BTreeMap;

use kdl::KdlNode;
use mcman_kdl::{Errors, KdlMaybeRead, KdlNamedNode};
use mcman_model::{addons::Addon, platform::Platform};

use crate::{Entry, EntryId, EntryKind, PackHeader};

impl PackHeader {
    pub(crate) fn pack_entry(&self) -> Entry {
        let mut entry = Entry::new(EntryId::of_the_pack(), EntryKind::Pack, self.name.clone());
        entry.takes = vec![Addon::NODE_NAME];
        entry.details = self.version_details();

        entry
    }

    pub(crate) fn version_details(&self) -> Vec<(&'static str, String)> {
        [
            ("minecraft", self.minecraft.clone().unwrap_or_default()),
            ("loader", self.loaders.join(", ")),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .collect()
    }

    pub fn of_versions(name: String, versions: &BTreeMap<String, String>) -> Self {
        let versions: BTreeMap<&str, &String> = versions
            .iter()
            .map(|(platform, version)| (platform.trim_end_matches("-loader"), version))
            .collect();

        Self {
            targets: Vec::new(),
            name,
            minecraft: versions.get("minecraft").map(|&version| version.clone()),
            platforms: versions
                .iter()
                .filter_map(|(platform, version)| platform_named(platform, version))
                .collect(),
            loaders: versions
                .keys()
                .filter(|key| !matches!(**key, "minecraft" | "unsup"))
                .flat_map(|&key| match key {
                    "quilt" => vec!["quilt".to_owned(), "fabric".to_owned()],
                    _ => vec![key.to_owned()],
                })
                .collect(),
        }
    }
}

fn platform_named(name: &str, version: &str) -> Option<Platform> {
    let mut node = KdlNode::new("platform");
    node.push(name);
    let property = match name {
        "fabric" | "quilt" | "neoforge" | "forge" => "loader",
        _ => "version",
    };
    node.push((property, version));

    <Platform as KdlMaybeRead>::read(&node, &mut Errors::default())
}
