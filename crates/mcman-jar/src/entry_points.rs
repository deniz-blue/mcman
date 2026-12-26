use std::io::{Read, Seek};

use cafebabe::{
    attributes::{Annotation, AnnotationElementValue, AttributeData},
    descriptors::FieldType,
    parse_class_with_options, ParseOptions,
};
use mcman_types::Side;
use memchr::memmem;
use zip::ZipArchive;

const MOD_ANNOTATION: &str = "net/neoforged/fml/common/Mod";

pub fn side(jar: &mut ZipArchive<impl Read + Seek>) -> Side {
    let descriptor = format!("L{MOD_ANNOTATION};");
    let mentions_mod = memmem::Finder::new(&descriptor);
    let mut only: Option<Side> = None;
    let mut class = Vec::new();

    for index in 0..jar.len() {
        class.clear();
        let Ok(mut entry) = jar.by_index(index) else {
            continue;
        };
        if !entry.name().ends_with(".class") || entry.read_to_end(&mut class).is_err() {
            continue;
        }
        if mentions_mod.find(&class).is_none() {
            continue;
        }
        let mut options = ParseOptions::default();
        options.parse_bytecode(false);
        let Ok(parsed) = parse_class_with_options(&class, &options) else {
            continue;
        };
        let entry_points = parsed
            .attributes
            .iter()
            .filter_map(|attribute| match &attribute.data {
                AttributeData::RuntimeVisibleAnnotations(annotations) => Some(annotations),
                _ => None,
            })
            .flatten()
            .filter(|annotation| is_mod_annotation(annotation));

        for annotation in entry_points {
            match (annotation_side(annotation), only) {
                (Side::Both, _) => return Side::Both,
                (side, Some(held)) if held != side => return Side::Both,
                (side, _) => only = Some(side),
            }
        }
    }

    only.unwrap_or(Side::Both)
}

fn is_mod_annotation(annotation: &Annotation<'_>) -> bool {
    matches!(
        &annotation.type_descriptor.field_type,
        FieldType::Object(name) if **name == *MOD_ANNOTATION
    )
}

fn annotation_side(annotation: &Annotation<'_>) -> Side {
    let dists: Vec<&str> = annotation
        .elements
        .iter()
        .filter(|element| element.name == "dist")
        .flat_map(|element| match &element.value {
            AnnotationElementValue::ArrayValue(values) => values.as_slice(),
            single => std::slice::from_ref(single),
        })
        .filter_map(|value| match value {
            AnnotationElementValue::EnumConstant { const_name, .. } => Some(const_name.as_ref()),
            _ => None,
        })
        .collect();

    match dists.as_slice() {
        ["CLIENT"] => Side::Client,
        ["DEDICATED_SERVER"] => Side::Server,
        _ => Side::Both,
    }
}
