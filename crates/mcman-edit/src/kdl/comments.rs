use std::sync::LazyLock;

use mcman_model::manifest::Manifest;

pub fn heading_start(above: &str) -> usize {
    let mut start = above.len();
    while let Some(higher) = note_above(above, start) {
        start = higher;
    }

    start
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

    (line.trim_start().starts_with("//") && !is_disabled_entry(line)).then_some(start)
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |newline| newline + 1)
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

fn is_disabled_entry(line: &str) -> bool {
    static LINE_NAMES: LazyLock<Vec<&str>> = LazyLock::new(|| {
        let manifest = Manifest::describe();

        manifest.children.iter().map(|child| child.name).collect()
    });
    let commented = line.trim_start_matches([' ', '\t', '/', '*', '-']);

    LINE_NAMES.iter().any(|name| {
        commented
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(' '))
    })
}
