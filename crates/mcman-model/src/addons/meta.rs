use std::fmt;

use kdl::KdlNode;
use mcman_kdl::{write_entries, KdlRead, KdlWrite, Reader};
use mcman_types::Side;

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

    pub fn installs_on(&self, target_side: Side) -> bool {
        self.side.unwrap_or_default().overlaps(target_side)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PackageMeta {
    pub side: Side,
    pub overwrite: Option<bool>,
}

impl From<&AddonMeta> for PackageMeta {
    fn from(declared: &AddonMeta) -> Self {
        Self {
            side: declared.side.unwrap_or_default(),
            overwrite: declared.overwrite,
        }
    }
}

impl KdlRead for PackageMeta {
    fn read(reader: &mut Reader) -> Self {
        Self::from(&AddonMeta::read(reader))
    }
}

impl KdlWrite for PackageMeta {
    fn write(&self, node: &mut KdlNode) {
        let narrowed_side = Some(self.side).filter(|side| *side != Side::Both);

        AddonMeta {
            side: narrowed_side,
            overwrite: self.overwrite,
        }
        .write(node);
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
