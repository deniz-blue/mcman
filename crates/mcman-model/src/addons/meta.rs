use std::fmt;

use kdl::KdlNode;
use mcman_kdl::{
    push_property, write_entries, EntryDescription, KdlRead, KdlWrite, Reader, ValueKind,
};
use mcman_types::Side;
use serde::{Deserialize, Serialize};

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

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct OptionalInstall {
    pub on_by_default: bool,
    pub description: Option<String>,
}

#[serde_with::skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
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

    pub fn unless_default(self) -> Option<Self> {
        Some(self).filter(|meta| *meta != Self::default())
    }

    pub fn side(&self) -> Side {
        self.side.unwrap_or_default()
    }

    pub fn installs_on(&self, target_side: Side) -> bool {
        self.side().overlaps(target_side)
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
        push_property(node, &SIDE, self.side.map(Side::name));
        push_property(node, &OVERWRITE, self.overwrite);
        push_property(node, &DISPLAY_NAME, self.display_name.as_deref());
        push_property(node, &METAFILE, self.metafile.as_deref());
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
