use std::fmt;

use kdl::KdlNode;
use mcman_kdl::{write_entries, KdlRead, KdlWrite, Reader};

use crate::platform::Side;

const SIDE_PROPERTY: &str = "meta:side";
const OVERWRITE_PROPERTY: &str = "meta:overwrite";

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AddonMeta {
    pub side: Option<Side>,
    pub overwrite: Option<bool>,
}

impl AddonMeta {
    pub fn or(&self, enclosing: &AddonMeta) -> AddonMeta {
        AddonMeta {
            side: self.side.or(enclosing.side),
            overwrite: self.overwrite.or(enclosing.overwrite),
        }
    }

    pub fn installs_on(&self, target_side: Option<Side>) -> bool {
        match (self.side, target_side) {
            (Some(side), Some(target_side)) => side == target_side,
            (None, _) | (_, None) => true,
        }
    }
}

impl KdlRead for AddonMeta {
    fn read(reader: &mut Reader) -> Self {
        Self {
            side: reader.parsed_property(SIDE_PROPERTY),
            overwrite: reader.bool_property(OVERWRITE_PROPERTY),
        }
    }
}

impl KdlWrite for AddonMeta {
    fn write(&self, node: &mut KdlNode) {
        if let Some(side) = self.side {
            node.push((SIDE_PROPERTY, side.name()));
        }
        if let Some(overwrite) = self.overwrite {
            node.push((OVERWRITE_PROPERTY, overwrite));
        }
    }
}

impl fmt::Display for AddonMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_entries(self, f)
    }
}
