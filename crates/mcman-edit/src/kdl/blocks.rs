use std::{ops::Range, sync::LazyLock};

use kdl::{KdlDocument, KdlNode};
use mcman_model::manifest::Manifest;

use crate::{kdl::nodes, EditError, EntryId};

pub fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |newline| newline + 1)
}

pub fn line_end(text: &str, at: usize) -> usize {
    text[at..]
        .find('\n')
        .map_or(text.len(), |newline| at + newline + 1)
}

pub fn indent_of(text: &str, at: usize) -> &str {
    let line = &text[line_start(text, at)..];
    let width = line.len() - line.trim_start_matches([' ', '\t']).len();

    &line[..width]
}

fn is_only_a_tail(rest: &str) -> bool {
    let rest = rest.trim().trim_start_matches(';').trim_start();

    rest.is_empty() || rest.starts_with("//") || (rest.starts_with("/*") && rest.ends_with("*/"))
}

pub fn own_lines(text: &str, node: &KdlNode) -> Result<Range<usize>, EditError> {
    let start = line_start(text, nodes::start(node));
    let last = nodes::end(node).saturating_sub(1).max(nodes::start(node));
    let end = line_end(text, last);
    let before = &text[start..nodes::start(node)];
    let after = &text[nodes::end(node).min(end)..end];

    match before.trim().is_empty() && is_only_a_tail(after) {
        true => Ok(start..end),
        false => Err(EditError::SharedLine),
    }
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

fn is_note(line: &str) -> bool {
    is_comment(line) && !is_disabled_entry(line)
}

fn block_comment_start(text: &str, closed: usize) -> Option<usize> {
    let mut depth = 0_usize;

    for (at, pair) in text.as_bytes()[..closed].windows(2).enumerate().rev() {
        match pair {
            b"*/" => depth += 1,
            b"/*" => depth = depth.checked_sub(1)?,
            _ => continue,
        }
        if depth == 0 {
            return Some(at);
        }
    }

    None
}

fn note_above(text: &str, at: usize) -> Option<usize> {
    let start = line_start(text, at.checked_sub(1)?);
    let line = &text[start..at];
    let closed = start + line.trim_end().len();

    if line.trim_end().ends_with("*/") {
        if let Some(opened) = block_comment_start(text, closed) {
            let first = line_start(text, opened);
            let stands_alone = text[first..opened].trim().is_empty();
            let is_disabled = text[opened..closed].lines().any(is_disabled_entry);

            return (stands_alone && !is_disabled).then_some(first);
        }
    }

    is_note(line).then_some(start)
}

static LINE_NAMES: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let manifest = Manifest::describe();

    manifest.children.iter().map(|child| child.name).collect()
});

fn is_disabled_entry(line: &str) -> bool {
    let commented = line.trim_start_matches([' ', '\t', '/', '*', '-']);

    LINE_NAMES.iter().any(|name| {
        commented
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(' '))
    })
}

fn ends_a_run(rest: &str) -> bool {
    let next = rest.lines().next().unwrap_or_default().trim_start();

    next.is_empty() || next.starts_with('}') || next.starts_with("//") || next.starts_with("/*")
}

pub fn block(text: &str, node: &KdlNode) -> Result<Range<usize>, EditError> {
    let lines = own_lines(text, node)?;
    let mut start = lines.start;

    if ends_a_run(&text[lines.end..]) {
        while let Some(above) = note_above(text, start) {
            start = above;
        }
    }

    Ok(start..lines.end)
}

pub fn opened(text: &str, id: &EntryId) -> Result<String, EditError> {
    let document = nodes::document(text)?;
    let node = nodes::node(&document, id)?;
    let unchanged = || Ok(text.to_owned());
    let Some([child]) = node.children().map(KdlDocument::nodes) else {
        return unchanged();
    };
    let (start, end) = (nodes::start(child), nodes::end(child));
    let (Some(open), Some(close)) = (text[..start].rfind('{'), text[end..].find('}')) else {
        return unchanged();
    };
    let close = end + close;
    let is_alone_on_the_line = !text[open..close].contains('\n')
        && text[open + 1..start].trim().is_empty()
        && text[end..close].trim_matches([' ', '\t', ';']).is_empty();
    if !is_alone_on_the_line {
        return unchanged();
    }

    let indent = indent_of(text, nodes::start(node));
    let inner = format!("{indent}{}", indent_unit(text));
    let child = text[start..end].trim_end_matches([' ', '\t', ';']);

    Ok(format!(
        "{}{{\n{inner}{child}\n{indent}{}",
        &text[..open],
        &text[close..]
    ))
}

pub fn opened_around(text: &str, id: &EntryId) -> Result<String, EditError> {
    match nodes::indices(id)?.split_last() {
        Some((_, parent)) if !parent.is_empty() => opened(text, &nodes::id_of(parent)),
        _ => Ok(text.to_owned()),
    }
}

pub fn indent_unit(text: &str) -> &str {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
        .filter(|indent| !indent.is_empty())
        .min_by_key(|indent| indent.len())
        .unwrap_or("\t")
}

pub fn reindent(block: &str, from: &str, to: &str) -> String {
    let mut lines = String::new();

    for line in block.split_inclusive('\n') {
        match line.strip_prefix(from) {
            Some(rest) if !line.trim().is_empty() => {
                lines.push_str(to);
                lines.push_str(rest);
            }
            _ => lines.push_str(line),
        }
    }

    if !lines.ends_with('\n') {
        lines.push('\n');
    }

    lines
}
