use kdl::{KdlEntry, KdlNode, KdlValue};
use mcman_kdl::{DescribedEntry, NodeDescription, Position, ValueKind};
use mcman_model::{addons::AddonSource, platform::DOES_NOTHING_YET, value::ModelValue};

use crate::{kdl::describe, AllowedValue, EntryField, FieldKind};

fn text_of(value: &KdlValue) -> Option<String> {
    match value {
        KdlValue::String(text) => Some(text.clone()),
        KdlValue::Integer(number) => Some(number.to_string()),
        KdlValue::Float(number) => Some(number.to_string()),
        KdlValue::Bool(true) => Some("yes".to_owned()),
        KdlValue::Bool(false) => Some("no".to_owned()),
        KdlValue::Null => None,
    }
}

fn positional(node: &KdlNode, index: usize) -> Option<&KdlValue> {
    node.entries()
        .iter()
        .filter(|entry| entry.name().is_none())
        .nth(index)
        .map(KdlEntry::value)
}

pub fn written(node: &KdlNode, name: &str, position: Position) -> Option<String> {
    let value = match position {
        Position::Argument(index) => positional(node, index),
        Position::Property => node.get(name),
        Position::ArgumentOrProperty(index) => node.get(name).or_else(|| positional(node, index)),
    };

    value.and_then(text_of)
}

pub fn applies(node: &KdlNode, entry: &DescribedEntry, entries: &[DescribedEntry]) -> bool {
    let Some((deciding, wanted)) = entry.only_with else {
        return true;
    };
    let chosen = entries
        .iter()
        .find(|other| other.entry.name == deciding.name)
        .and_then(|other| written(node, deciding.name, other.position));

    chosen.as_deref().or(deciding.default) == Some(wanted)
}

fn kind_of(entry: &DescribedEntry, description: &NodeDescription) -> FieldKind {
    match entry.entry.values {
        ValueKind::Number => FieldKind::Number,
        ValueKind::Boolean => FieldKind::YesOrNo,
        ValueKind::OneOf(choices) => FieldKind::Choice(choices.to_vec()),
        ValueKind::Variant => FieldKind::Choice(
            description
                .variants
                .iter()
                .map(|variant| AllowedValue::new(variant.name, variant.meaning))
                .collect(),
        ),
        ValueKind::Domain(_) => match entry.entry.values.domain::<ModelValue>() {
            Some(ModelValue::PlatformVersion(platform)) => FieldKind::PlatformVersion(*platform),
            _ => FieldKind::Text,
        },
        _ => FieldKind::Text,
    }
}

fn field_of(node: &KdlNode, entry: &DescribedEntry, description: &NodeDescription) -> EntryField {
    EntryField {
        name: entry.entry.name.to_owned(),
        value: written(node, entry.entry.name, entry.position),
        default: entry.entry.default.map(str::to_owned),
        kind: kind_of(entry, description),
        required: entry.required,
        is_argument: entry.argument_index().is_some(),
    }
}

fn undescribed(node: &KdlNode, known: &[EntryField]) -> Vec<EntryField> {
    node.entries()
        .iter()
        .filter_map(|entry| Some((entry.name()?.value(), entry.value())))
        .filter(|(name, _)| !known.iter().any(|field| field.name == *name))
        .map(|(name, value)| EntryField {
            name: name.to_owned(),
            value: text_of(value),
            default: None,
            kind: FieldKind::Text,
            required: false,
            is_argument: false,
        })
        .collect()
}

pub fn of(node: &KdlNode, description: &NodeDescription) -> Vec<EntryField> {
    let entries = describe::entries_of(node, description);
    let mut fields: Vec<EntryField> = entries
        .iter()
        .filter(|entry| applies(node, entry, &entries))
        .filter(|entry| {
            entry.entry.meaning != DOES_NOTHING_YET
                || written(node, entry.entry.name, entry.position).is_some()
        })
        .map(|entry| field_of(node, entry, description))
        .collect();

    if description.accepts_any_property {
        let extra = undescribed(node, &fields);
        fields.extend(extra);
    }

    fields
}

fn default_of(source: &AddonSource, field: &str) -> Option<String> {
    match source {
        AddonSource::File(file) if field == "path" => Some(file.path.to_string()),
        AddonSource::Download(download) if field == "path" => Some(download.path.to_string()),
        _ => None,
    }
}

pub fn of_source(
    source: &AddonSource,
    node: &KdlNode,
    description: &NodeDescription,
) -> Vec<EntryField> {
    let version = source.version_entry().map(|version| version.name);

    describe::entries_of(node, description)
        .iter()
        .filter(|entry| {
            entry.position == Position::Property
                || matches!(entry.entry.values, ValueKind::OneOf(_))
        })
        .filter(|entry| !entry.entry.name.starts_with("meta:"))
        .filter(|entry| Some(entry.entry.name) != version)
        .map(|entry| EntryField {
            default: default_of(source, entry.entry.name),
            ..field_of(node, entry, description)
        })
        .collect()
}
