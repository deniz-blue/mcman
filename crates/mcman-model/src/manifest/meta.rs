use std::{collections::BTreeMap, fmt};

use kdl::KdlNode;
use mcman_kdl::{EntryDescription, KdlNamedNode, KdlRead, KdlWrite, Reader, ValueKind};

const NAME: EntryDescription =
    EntryDescription::new("name", ValueKind::Text, "Modpack name").with_default("Target name");
const VERSION: EntryDescription = EntryDescription::new(
    "version",
    ValueKind::Text,
    "Modpack version, needed for mrpack and CurseForge",
);
const AUTHOR: EntryDescription = EntryDescription::new(
    "author",
    ValueKind::Text,
    "Modpack author, in packwiz and CurseForge",
);
const DESCRIPTION: EntryDescription = EntryDescription::new(
    "description",
    ValueKind::Text,
    "Modpack description, in packwiz and mrpack",
);

const UNSUP: EntryDescription = EntryDescription::new(
    "unsup",
    ValueKind::Text,
    "Version of unsup your players run, in packwiz",
);

const DECLARED: [&EntryDescription; 5] = [&NAME, &VERSION, &AUTHOR, &DESCRIPTION, &UNSUP];
const IN_A_MANIFEST: [&EntryDescription; DECLARED.len()] =
    [&NAME, &AUTHOR, &VERSION, &DESCRIPTION, &UNSUP];

#[derive(Clone, PartialEq, Eq, Default)]
pub struct TargetMeta(BTreeMap<String, String>);

impl fmt::Debug for TargetMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl TargetMeta {
    pub fn get(&self, key: &str) -> Option<&String> {
        self.0.get(key)
    }

    pub fn pack_name<'a>(&'a self, target_name: &'a str) -> &'a str {
        self.0.get("name").map_or(target_name, String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn extend(&mut self, other: &TargetMeta) {
        self.0.extend(other.0.clone());
    }

    pub(super) fn to_manifest_kdl(&self) -> KdlNode {
        let mut entries: Vec<(&String, &String)> = self.0.iter().collect();
        entries.sort_by_key(|(key, _)| {
            let listed = IN_A_MANIFEST
                .iter()
                .position(|entry| entry.name == key.as_str());

            listed.unwrap_or(IN_A_MANIFEST.len())
        });
        let mut node = KdlNode::new(Self::NODE_NAME);
        for (key, value) in entries {
            node.push((key.as_str(), value.as_str()));
        }

        node
    }
}

impl FromIterator<(String, String)> for TargetMeta {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(properties: T) -> Self {
        Self(properties.into_iter().collect())
    }
}

impl KdlNamedNode for TargetMeta {
    const NODE_NAME: &'static str = "meta";
    const MEANING: &'static str = "Defines metadata";
}

impl KdlRead for TargetMeta {
    fn read(reader: &mut Reader) -> Self {
        Self(reader.any_properties(&DECLARED))
    }
}

impl KdlWrite for TargetMeta {
    fn write(&self, node: &mut KdlNode) {
        for (key, value) in &self.0 {
            node.push((key.as_str(), value.as_str()));
        }
    }
}
