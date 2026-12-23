use std::fmt;

use kdl::KdlNode;
use mcman_kdl::{write_entries, EntryDescription, KdlRead, KdlWrite, Reader, ValueKind};
use mcman_types::Side;

use crate::value::SIDES;

const SIDE: EntryDescription = EntryDescription::new(
    "meta:side",
    ValueKind::OneOf(SIDES),
    "where it is installed; both if left out",
);
const OVERWRITE: EntryDescription = EntryDescription::new(
    "meta:overwrite",
    ValueKind::Boolean,
    "whether an update replaces a file changed by hand; #false keeps the player's own version in a packwiz pack",
);

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AddonMeta {
    pub side: Option<Side>,
    pub overwrite: Option<bool>,
}

impl AddonMeta {
    pub const SIDE_PROPERTY: &str = SIDE.name;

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
            side: reader.parsed_property(&SIDE),
            overwrite: reader.bool_property(&OVERWRITE),
        }
    }
}

impl KdlWrite for AddonMeta {
    fn write(&self, node: &mut KdlNode) {
        if let Some(side) = self.side {
            node.push((SIDE.name, side.name()));
        }
        if let Some(overwrite) = self.overwrite {
            node.push((OVERWRITE.name, overwrite));
        }
    }
}

impl fmt::Display for AddonMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_entries(self, f)
    }
}
