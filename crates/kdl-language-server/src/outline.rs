use lsp_types::{DocumentSymbol, FoldingRange, SymbolKind};
use mcman_kdl::loose::{LooseDocument, LooseNode};

use crate::documents::OpenDocument;

pub fn symbols(open: &OpenDocument) -> Vec<DocumentSymbol> {
    let loose = LooseDocument::parse(&open.document.text);

    loose
        .nodes
        .iter()
        .filter(|node| !node.disabled)
        .map(|node| symbol(open, node))
        .collect()
}

#[allow(deprecated)]
fn symbol(open: &OpenDocument, node: &LooseNode) -> DocumentSymbol {
    let arguments: Vec<&str> = node.arguments().map(|word| word.text.as_str()).collect();
    let children = node
        .children()
        .iter()
        .filter(|child| !child.disabled)
        .map(|child| symbol(open, child))
        .collect();
    let kind = match node.block {
        Some(_) => SymbolKind::NAMESPACE,
        None => SymbolKind::FIELD,
    };
    let name = match arguments.is_empty() {
        true => node.name.text.clone(),
        false => format!("{} {}", node.name.text, arguments.join(" ")),
    };

    DocumentSymbol {
        name,
        detail: None,
        kind,
        tags: None,
        deprecated: None,
        range: open.range(&node.range),
        selection_range: open.range(&node.name.range),
        children: Some(children),
    }
}

pub fn folding(open: &OpenDocument) -> Vec<FoldingRange> {
    let loose = LooseDocument::parse(&open.document.text);

    loose
        .walk()
        .into_iter()
        .filter_map(|(_, node)| {
            let block = node.block.as_ref()?;
            let start_line = open.position(block.open).line;
            let end_line = open.position(block.close?).line.checked_sub(1)?;

            (end_line > start_line).then(|| FoldingRange {
                start_line,
                end_line,
                ..FoldingRange::default()
            })
        })
        .collect()
}
