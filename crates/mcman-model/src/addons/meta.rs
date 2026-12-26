use std::fmt;

use kdl::KdlNode;
use mcman_kdl::{write_entries, EntryDescription, KdlRead, KdlWrite, Reader, ValueKind};
use mcman_types::Side;

use crate::value::SIDES;

const SIDE: EntryDescription = EntryDescription::new(
    "meta:side",
    ValueKind::OneOf(SIDES),
    "Restrict to client or server",
)
.with_default("any");
const OVERWRITE: EntryDescription = EntryDescription::new(
    "meta:overwrite",
    ValueKind::Boolean,
    "Overwrite if changed in output",
);

const DISPLAY_NAME: EntryDescription = EntryDescription::new(
    "meta:display-name",
    ValueKind::Text,
    "Name players see for this entry, in a packwiz pack",
);
const METAFILE: EntryDescription = EntryDescription::new(
    "meta:metafile",
    ValueKind::Text,
    "Name of this entry's metafile in a packwiz pack",
);
const OPTIONAL: EntryDescription = EntryDescription::new(
    "meta:optional",
    ValueKind::Boolean,
    "Players choose whether to install it, in a packwiz pack",
);
const ON_BY_DEFAULT: EntryDescription = EntryDescription::new(
    "meta:on-by-default",
    ValueKind::Boolean,
    "An optional one starts turned on",
);
const OPTIONAL_DESCRIPTION: EntryDescription = EntryDescription::new(
    "meta:optional-description",
    ValueKind::Text,
    "What players read beside the choice of an optional one",
);

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct OptionalInstall {
    pub on_by_default: bool,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AddonMeta {
    pub side: Option<Side>,
    pub overwrite: Option<bool>,
    pub display_name: Option<String>,
    pub metafile: Option<String>,
    pub optional: Option<OptionalInstall>,
}

impl AddonMeta {
    pub const SIDE_PROPERTY: &str = SIDE.name;

    pub fn or(&self, enclosing: &AddonMeta) -> AddonMeta {
        AddonMeta {
            side: self.side.or(enclosing.side),
            overwrite: self.overwrite.or(enclosing.overwrite),
            display_name: self.display_name.clone(),
            metafile: self.metafile.clone(),
            optional: self.optional.clone().or_else(|| enclosing.optional.clone()),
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
    pub display_name: Option<String>,
    pub metafile: Option<String>,
    pub optional: Option<OptionalInstall>,
}

impl From<&AddonMeta> for PackageMeta {
    fn from(declared: &AddonMeta) -> Self {
        Self {
            side: declared.side.unwrap_or_default(),
            overwrite: declared.overwrite,
            display_name: declared.display_name.clone(),
            metafile: declared.metafile.clone(),
            optional: declared.optional.clone(),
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
            display_name: self.display_name.clone(),
            metafile: self.metafile.clone(),
            optional: self.optional.clone(),
        }
        .write(node);
    }
}

impl KdlRead for AddonMeta {
    fn read(reader: &mut Reader) -> Self {
        let mut meta = AddonMeta::read_for_several_files(reader);
        meta.display_name = reader.property(&DISPLAY_NAME);
        meta.metafile = reader.property(&METAFILE);

        meta
    }
}

impl AddonMeta {
    pub fn read_for_several_files(reader: &mut Reader) -> Self {
        let side = reader.parsed_property(&SIDE);
        let overwrite = reader.bool_property(&OVERWRITE);
        let is_optional = reader.flag_property(&OPTIONAL);
        let choice = reader.only_with(&OPTIONAL, "yes", is_optional, |reader| OptionalInstall {
            on_by_default: reader.flag_property(&ON_BY_DEFAULT),
            description: reader.property(&OPTIONAL_DESCRIPTION),
        });

        Self {
            side,
            overwrite,
            display_name: None,
            metafile: None,
            optional: choice.filter(|_| is_optional),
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
        if let Some(display_name) = &self.display_name {
            node.push((DISPLAY_NAME.name, display_name.as_str()));
        }
        if let Some(metafile) = &self.metafile {
            node.push((METAFILE.name, metafile.as_str()));
        }
        if let Some(choice) = &self.optional {
            node.push((OPTIONAL.name, true));
            if choice.on_by_default {
                node.push((ON_BY_DEFAULT.name, true));
            }
            if let Some(description) = &choice.description {
                node.push((OPTIONAL_DESCRIPTION.name, description.as_str()));
            }
        }
    }
}

impl fmt::Display for AddonMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_entries(self, f)
    }
}
