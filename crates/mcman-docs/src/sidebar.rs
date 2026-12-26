use serde_json::{json, Value};

use crate::{commands::CommandPage, pages::ReferencePage};

pub fn to_json(pages: &[ReferencePage], commands: &[CommandPage]) -> String {
    let commands: Vec<Value> = commands
        .iter()
        .map(
            |page| json!({ "text": page.name, "link": format!("/reference/{}", page.file_stem()) }),
        )
        .collect();

    format!(
        "{:#}\n",
        json!({ "manifest": manifest_items(pages), "commands": commands })
    )
}

fn manifest_items(pages: &[ReferencePage]) -> Vec<Value> {
    pages
        .iter()
        .filter(|page| !is_inside_another(page))
        .map(|page| {
            let inside: Vec<Value> = pages
                .iter()
                .filter(|inner| is_inside_another(inner))
                .filter(|inner| inner.key.starts_with(&format!("{}/", page.key)))
                .map(item)
                .collect();

            let mut group = item(page);
            if !inside.is_empty() {
                group["collapsed"] = json!(true);
                group["items"] = json!(inside);
            }

            group
        })
        .collect()
}

fn is_inside_another(page: &ReferencePage) -> bool {
    page.key.contains('/')
}

fn item(page: &ReferencePage) -> Value {
    json!({ "text": page.sidebar_name, "link": page.link() })
}
