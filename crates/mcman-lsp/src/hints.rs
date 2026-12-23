use kdl_language_server::{nodes, Document, Hint, NodeAt};
use mcman_model::manifest::Manifest;
use mcman_ops::context::AppContext;

use crate::{entries::PackEntries, lookups};

pub async fn of_versions(context: &AppContext, document: &Document) -> Vec<Hint> {
    let Some(entries) = PackEntries::look_up(context, document).await else {
        return Vec::new();
    };

    nodes(&Manifest::describe(), &document.text)
        .iter()
        .filter_map(|node| hint(&entries, &document.text, node))
        .collect()
}

fn hint(entries: &PackEntries, text: &str, node: &NodeAt) -> Option<Hint> {
    let written = lookups::modrinth_version(node)?;
    let entry = entries.at(node.range.start)?;
    let info = entries.info(&entry)?;
    let readable = info
        .version_number
        .clone()
        .filter(|number| *number != written.text);
    let update = entries
        .update_for(&entry)
        .map(|release| format!("↑ {}", release.version_number));
    let parts: Vec<String> = readable.into_iter().chain(update).collect();

    (!parts.is_empty()).then(|| Hint {
        offset: text[..written.range.end].len(),
        label: parts.join("  "),
        tooltip: None,
    })
}
