use serde_json::{json, Value};

use crate::pages::ReferencePage;

pub fn to_json(pages: &[ReferencePage]) -> String {
    let groups: Vec<Value> = pages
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
        .collect();

    format!("{:#}\n", Value::from(groups))
}

fn is_inside_another(page: &ReferencePage) -> bool {
    page.key.contains('/')
}

fn item(page: &ReferencePage) -> Value {
    json!({ "text": page.sidebar_name, "link": page.link() })
}
