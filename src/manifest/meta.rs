use std::{collections::BTreeMap, fmt};

use kdl::KdlNode;

use crate::core::kdl::{KdlNamedNode, KdlRead, KdlWrite, Reader};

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
}

impl KdlNamedNode for TargetMeta {
    const NODE_NAME: &'static str = "meta";
}

impl KdlRead for TargetMeta {
    fn read(reader: &mut Reader) -> Self {
        Self(reader.properties())
    }
}

impl KdlWrite for TargetMeta {
    fn write(&self, node: &mut KdlNode) {
        for (key, value) in &self.0 {
            node.push((key.as_str(), value.as_str()));
        }
    }
}
