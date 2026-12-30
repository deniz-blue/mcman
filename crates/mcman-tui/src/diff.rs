use std::{borrow::Cow, path::Path};

use mcman_edit::{FileContents, FileRewrite};
use similar::TextDiff;
use textwrap::{Options, WrapAlgorithm};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    File,
    Hunk,
    Added,
    Removed,
    Same,
}

pub fn lines(changes: &[FileRewrite], root: &Path) -> Vec<(LineKind, String)> {
    let mut lines = Vec::new();

    for change in changes {
        let name = change.path.strip_prefix(root).unwrap_or(&change.path);
        let note = match (&change.before, &change.after) {
            (None, _) => " (new)",
            (_, None) => " (deleted)",
            _ => "",
        };
        if !lines.is_empty() {
            lines.push((LineKind::Same, String::new()));
        }
        lines.push((LineKind::File, format!("{}{note}", name.display())));
        file_lines(change, &mut lines);
    }

    lines
}

pub fn rows_repeating_marker(line: &str, width: usize) -> Vec<String> {
    let (marker, rest) = line.split_at(usize::from(line.starts_with(['-', '+', ' '])));
    let words = rest.trim_start_matches(' ');
    let before_every_row = format!("{marker}{}", &rest[..rest.len() - words.len()]);
    let options = Options::new(width)
        .initial_indent(&before_every_row)
        .subsequent_indent(&before_every_row)
        .wrap_algorithm(WrapAlgorithm::FirstFit);

    textwrap::wrap(words, options)
        .into_iter()
        .map(Cow::into_owned)
        .collect()
}

fn file_lines(change: &FileRewrite, lines: &mut Vec<(LineKind, String)>) {
    let text_of = |contents: &Option<FileContents>| {
        let text = contents.as_ref().and_then(FileContents::text);

        text.unwrap_or_default().to_owned()
    };
    let before = text_of(&change.before);
    let after = text_of(&change.after);
    let diff = TextDiff::from_lines(&before, &after);
    let unified = diff.unified_diff().context_radius(2).to_string();

    lines.extend(unified.lines().map(|line| {
        let kind = match line.chars().next() {
            Some('@') => LineKind::Hunk,
            Some('+') => LineKind::Added,
            Some('-') => LineKind::Removed,
            _ => LineKind::Same,
        };

        (kind, line.replace('\t', "    "))
    }));
}

#[cfg(test)]
mod tests {
    use super::rows_repeating_marker;

    #[test]
    fn a_wrapped_line_keeps_its_marker_and_indent_on_every_row() {
        assert_eq!(
            rows_repeating_marker("-    one two three", 14),
            ["-    one two", "-    three"]
        );
        assert_eq!(
            rows_repeating_marker("+  abcdefghij", 8),
            ["+  abcde", "+  fghij"]
        );
        assert_eq!(rows_repeating_marker("mcman.lock", 40), ["mcman.lock"]);
    }
}
