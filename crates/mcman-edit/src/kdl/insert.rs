use kdl::{KdlDocument, KdlNode};

use crate::{
    kdl::{blocks, nodes},
    EditError, EntryId, InsertionPoint,
};

pub fn insert(
    text: &str,
    place: &InsertionPoint,
    block: &str,
    from: &str,
) -> Result<(String, EntryId), EditError> {
    let text = &match place {
        InsertionPoint::Into(id) => blocks::opened(text, id)?,
        InsertionPoint::Before(id) | InsertionPoint::After(id) => blocks::opened_around(text, id)?,
        InsertionPoint::End => text.to_owned(),
    };
    let document = nodes::document(text)?;

    match place {
        InsertionPoint::End => Ok(append(text, &document, block, from)),
        InsertionPoint::Before(id) => before(text, &document, id, block, from),
        InsertionPoint::After(id) => after(text, &document, id, block, from),
        InsertionPoint::Into(id) => into(text, &document, id, block, from),
    }
}

fn append(text: &str, document: &KdlDocument, block: &str, from: &str) -> (String, EntryId) {
    let mut result = text.to_owned();

    if !result.is_empty() && !result.ends_with('\n') {
        result.push('\n');
    }
    result.push_str(&blocks::reindent(block, from, ""));

    (result, nodes::id_of(&[document.nodes().len()]))
}

fn splice(text: &str, at: usize, inserted: &str) -> String {
    let newline = if at > 0 && !text[..at].ends_with('\n') {
        "\n"
    } else {
        ""
    };

    format!("{}{newline}{inserted}{}", &text[..at], &text[at..])
}

fn before(
    text: &str,
    document: &KdlDocument,
    id: &EntryId,
    block: &str,
    from: &str,
) -> Result<(String, EntryId), EditError> {
    let node = nodes::node(document, id)?;
    let lines = blocks::block(text, node)?;
    let indent = blocks::indent_of(text, nodes::start(node));
    let result = splice(text, lines.start, &blocks::reindent(block, from, indent));

    Ok((result, id.clone()))
}

fn after(
    text: &str,
    document: &KdlDocument,
    id: &EntryId,
    block: &str,
    from: &str,
) -> Result<(String, EntryId), EditError> {
    let node = nodes::node(document, id)?;
    let lines = blocks::own_lines(text, node)?;
    let indent = blocks::indent_of(text, nodes::start(node));
    let result = splice(text, lines.end, &blocks::reindent(block, from, indent));
    let mut indices = nodes::indices(id)?;
    if let Some(last) = indices.last_mut() {
        *last += 1;
    }

    Ok((result, nodes::id_of(&indices)))
}

fn into(
    text: &str,
    document: &KdlDocument,
    id: &EntryId,
    block: &str,
    from: &str,
) -> Result<(String, EntryId), EditError> {
    let parent = nodes::node(document, id)?;
    let children = parent
        .children()
        .map(KdlDocument::nodes)
        .unwrap_or_default();
    let indent = blocks::indent_of(text, nodes::start(parent));
    let inner = match children.last() {
        Some(last) => blocks::indent_of(text, nodes::start(last)).to_owned(),
        None => format!("{indent}{}", blocks::indent_unit(text)),
    };
    let lines = blocks::reindent(block, from, &inner);
    let result = if children.is_empty() {
        open_and_fill(text, parent, &lines, indent)?
    } else {
        before_closing_brace(text, parent, &lines)?
    };
    let mut indices = nodes::indices(id)?;
    indices.push(children.len());

    Ok((result, nodes::id_of(&indices)))
}

fn before_closing_brace(text: &str, parent: &KdlNode, lines: &str) -> Result<String, EditError> {
    let brace = text[..nodes::end(parent)]
        .rfind('}')
        .ok_or(EditError::SharedLine)?;
    let start = blocks::line_start(text, brace);

    if text[start..brace].trim().is_empty() {
        Ok(splice(text, start, lines))
    } else {
        Err(EditError::SharedLine)
    }
}

fn open_and_fill(
    text: &str,
    parent: &KdlNode,
    lines: &str,
    indent: &str,
) -> Result<String, EditError> {
    let end = nodes::end(parent);

    if parent.children().is_none() {
        let entries_end = parent.entries().last().map_or_else(
            || parent.name().span().offset() + parent.name().span().len(),
            |entry| entry.span().offset() + entry.span().len(),
        );
        let (head, tail) = text.split_at(entries_end);

        return Ok(format!("{head} {{\n{lines}{indent}}}{tail}"));
    }

    let brace = text[..end].rfind('}').ok_or(EditError::SharedLine)?;
    let open = text[..brace].rfind('{').ok_or(EditError::SharedLine)?;

    if !text[open + 1..brace].trim().is_empty() {
        return Err(EditError::SharedLine);
    }

    Ok(format!(
        "{}{{\n{lines}{indent}{}",
        &text[..open],
        &text[brace..]
    ))
}
