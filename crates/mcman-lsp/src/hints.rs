use mcman_kdl_lsp::{nodes, Document, InlineHint, NodeAt};
use mcman_model::manifest::Manifest;
use mcman_resolve::context::AppContext;

use crate::{entries::PackEntries, lookups};

pub async fn of_versions(context: &AppContext, document: &Document) -> Vec<InlineHint> {
    let Some(entries) = PackEntries::look_up(context, document).await else {
        return Vec::new();
    };

    nodes(&Manifest::describe(), &document.text)
        .iter()
        .filter_map(|node| hint(&entries, &document.text, node))
        .collect()
}

fn hint(entries: &PackEntries, text: &str, node: &NodeAt) -> Option<InlineHint> {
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

    (!parts.is_empty()).then(|| InlineHint {
        offset: text[..written.range.end].len(),
        label: parts.join("  "),
        tooltip: None,
    })
}
