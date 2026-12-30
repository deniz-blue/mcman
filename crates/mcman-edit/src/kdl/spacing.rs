use kdl::{KdlDocument, KdlDocumentFormat, KdlEntry, KdlNode, KdlNodeFormat};

use crate::kdl::comments::heading_start;

pub fn indent_unit(text: &str) -> &str {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
        .filter(|indent| !indent.is_empty())
        .min_by_key(|indent| indent.len())
        .unwrap_or("\t")
}

pub fn indent_of(line: &KdlNode) -> &str {
    let last = line.format().map_or("", |format| {
        format.leading.rsplit('\n').next().unwrap_or_default()
    });

    &last[..last.len() - last.trim_start_matches([' ', '\t']).len()]
}

pub fn on_its_own_line(mut line: KdlNode) -> KdlNode {
    line.set_format(KdlNodeFormat {
        terminator: "\n".into(),
        ..KdlNodeFormat::default()
    });

    line
}

pub fn ensure_block(line: &mut KdlNode) {
    if line.children().is_some() {
        return;
    }
    line.ensure_children().set_format(KdlDocumentFormat {
        leading: "\n".into(),
        trailing: String::new(),
    });
    if let Some(format) = line.format_mut() {
        " ".clone_into(&mut format.before_children);
    }
}

pub fn separate_lines(block: &mut KdlDocument, closing: Option<&str>, unit: &str) {
    let inner = closing.map_or_else(String::new, |closing| format!("{closing}{unit}"));
    if closing.is_some() {
        let first = block.nodes_mut().first_mut().and_then(KdlNode::format_mut);
        if let Some(first) = first.filter(|first| !first.leading.contains('\n')) {
            first.leading = format!("\n{inner}{}", first.leading.trim_start());
        }
    }
    let mut joins_the_next = false;
    for format in block.nodes_mut().iter_mut().filter_map(KdlNode::format_mut) {
        if joins_the_next {
            let rest = format.leading.trim_start_matches([' ', '\t', '\r']);
            format.leading = match rest.strip_prefix('\n') {
                Some(below) => below.to_owned(),
                None => format!("{inner}{rest}"),
            };
        }
        joins_the_next = !format.terminator.ends_with('\n');
        if joins_the_next {
            let kept = format.before_terminator.trim_end().len();
            format.before_terminator.truncate(kept);
            "\n".clone_into(&mut format.terminator);
        }
    }
    if let (true, Some(closing), Some(end)) = (joins_the_next, closing, block.format_mut()) {
        if end.trailing.trim().is_empty() {
            closing.clone_into(&mut end.trailing);
        }
    }
}

pub fn ends_paragraph(next: Option<&KdlNode>) -> bool {
    next.and_then(KdlNode::format).is_none_or(|format| {
        let above = format.leading.trim_start_matches([' ', '\t', '\r']);

        above.starts_with('\n') || above.starts_with("//") || above.starts_with("/*")
    })
}

pub fn start_of_line(leading: &str, with_heading: bool, follows_brace: bool) -> usize {
    let line = leading.rfind('\n').map_or(0, |newline| newline + 1);
    if !with_heading {
        return line;
    }
    let after_brace_line = match leading.find('\n') {
        Some(newline) if follows_brace => newline + 1,
        _ => 0,
    };

    after_brace_line + heading_start(&leading[after_brace_line..line])
}

pub fn take_leading_from_below(
    block: &mut KdlDocument,
    at: usize,
    follows_brace: bool,
    line: &mut KdlNode,
) {
    let keeps_heading = ends_paragraph(block.nodes().get(at + 1));
    let Some(below) = block.nodes_mut().get_mut(at).and_then(KdlNode::format_mut) else {
        return;
    };
    let own = start_of_line(&below.leading, keeps_heading, follows_brace);
    let above: String = below.leading.drain(..own).collect();
    if let Some(format) = line.format_mut() {
        format.leading.insert_str(0, &above);
    }
}

pub fn take_trailing_of_block(block: &mut KdlDocument, line: &mut KdlNode, closing: Option<&str>) {
    let is_empty_block = closing.is_some() && block.nodes().is_empty();
    let (Some(end), Some(format)) = (block.format_mut(), line.format_mut()) else {
        return;
    };
    let mut tail = String::new();
    if is_empty_block {
        tail = std::mem::take(&mut end.leading);
    }
    tail.push_str(&end.trailing);
    let mut above = tail.trim_end_matches([' ', '\t']).to_owned();
    if !above.is_empty() && !above.ends_with('\n') {
        above.push('\n');
    }
    if is_empty_block && !above.starts_with(['\n', '\r']) {
        above.insert(0, '\n');
    }
    format.leading.insert_str(0, &above);
    closing.unwrap_or_default().clone_into(&mut end.trailing);
}

pub fn reindent(line: &mut KdlNode, to: &str) {
    let from = indent_of(line).to_owned();
    if from != to {
        shift(line, &from, to, true);
    }
}

fn shift(line: &mut KdlNode, from: &str, to: &str, starts_a_line: bool) {
    if let Some(format) = line.format_mut() {
        format.leading = shifted(&format.leading, from, to, starts_a_line);
    }
    for format in line
        .entries_mut()
        .iter_mut()
        .filter_map(KdlEntry::format_mut)
    {
        format.leading = shifted(&format.leading, from, to, false);
    }
    let Some(block) = line.children_mut() else {
        return;
    };
    for (index, child) in block.nodes_mut().iter_mut().enumerate() {
        shift(child, from, to, index > 0);
    }
    let is_empty = block.nodes().is_empty();
    if let Some(format) = block.format_mut() {
        format.leading = shifted(&format.leading, from, to, false);
        format.trailing = shifted(&format.trailing, from, to, !is_empty);
    }
}

fn shifted(text: &str, from: &str, to: &str, starts_a_line: bool) -> String {
    let last = text.split('\n').count() - 1;
    let lines: Vec<String> = text
        .split('\n')
        .enumerate()
        .map(|(index, line)| {
            let is_indented =
                (index > 0 || starts_a_line) && (index == last || !line.trim().is_empty());

            match line.strip_prefix(from) {
                Some(rest) if is_indented => format!("{to}{rest}"),
                _ => line.to_owned(),
            }
        })
        .collect();

    lines.join("\n")
}
