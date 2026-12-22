use kdl::{KdlDocument, KdlNode};

use crate::{EditError, EntryId};

pub fn document(text: &str) -> Result<KdlDocument, EditError> {
    text.parse()
        .map_err(|error: kdl::KdlError| EditError::Invalid(error.to_string()))
}

pub fn indices(id: &EntryId) -> Result<Vec<usize>, EditError> {
    id.0.split('/')
        .map(|index| index.parse().map_err(|_| EditError::NoSuchEntry))
        .collect()
}

pub fn id_of(indices: &[usize]) -> EntryId {
    let parts: Vec<String> = indices.iter().map(usize::to_string).collect();

    EntryId(parts.join("/"))
}

pub fn chain<'a>(document: &'a KdlDocument, id: &EntryId) -> Result<Vec<&'a KdlNode>, EditError> {
    let mut nodes = document.nodes();
    let mut chain = Vec::new();

    for index in indices(id)? {
        let node = nodes.get(index).ok_or(EditError::NoSuchEntry)?;
        nodes = node.children().map(KdlDocument::nodes).unwrap_or_default();
        chain.push(node);
    }

    Ok(chain)
}

pub fn node<'a>(document: &'a KdlDocument, id: &EntryId) -> Result<&'a KdlNode, EditError> {
    chain(document, id)?
        .pop()
        .ok_or(EditError::NoSuchEntry)
}

pub fn argument(node: &KdlNode, index: usize) -> Option<&str> {
    node.entries()
        .iter()
        .filter(|entry| entry.name().is_none())
        .nth(index)
        .and_then(|entry| entry.value().as_string())
}

pub fn property<'a>(node: &'a KdlNode, name: &str) -> Option<&'a str> {
    node.get(name).and_then(|value| value.as_string())
}

pub fn start(node: &KdlNode) -> usize {
    node.span().offset()
}

pub fn end(node: &KdlNode) -> usize {
    node.span().offset() + node.span().len()
}
