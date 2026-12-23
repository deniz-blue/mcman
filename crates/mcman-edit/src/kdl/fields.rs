use std::sync::LazyLock;

use kdl::{KdlNode, KdlValue};
use mcman_kdl::{NodeDescription, Position, ValueKind};
use mcman_model::addons::AddonSource;

use crate::{Field, FieldKind};

static SOURCES: LazyLock<Vec<NodeDescription>> = LazyLock::new(AddonSource::describe_variants);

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

fn default_of(source: &AddonSource, field: &str) -> Option<String> {
    match source {
        AddonSource::File(file) if field == "path" => Some(file.path.to_string()),
        AddonSource::Download(download) if field == "path" => Some(download.path.to_string()),
        _ => None,
    }
}

pub fn of(source: &AddonSource, node: &KdlNode) -> Vec<Field> {
    let version = source.version_entry().map(|version| version.name);
    let described = SOURCES
        .iter()
        .find(|described| described.name == source.type_name());

    described
        .into_iter()
        .flat_map(|described| &described.entries)
        .filter(|field| field.position == Position::Property)
        .filter(|field| Some(field.entry.name) != version)
        .map(|field| Field {
            name: field.entry.name,
            value: node.get(field.entry.name).and_then(text_of),
            default: default_of(source, field.entry.name),
            kind: match field.entry.values {
                ValueKind::Number => FieldKind::Number,
                ValueKind::Boolean => FieldKind::YesOrNo,
                _ => FieldKind::Text,
            },
        })
        .collect()
}
