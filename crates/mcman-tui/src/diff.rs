use std::path::Path;

use mcman_edit::FileChange;
use similar::TextDiff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    File,
    Hunk,
    Added,
    Removed,
    Same,
}

pub fn lines(changes: &[FileChange], root: &Path) -> Vec<(LineKind, String)> {
    let mut lines = Vec::new();

    for change in changes {
        let name = change.path.strip_prefix(root).unwrap_or(&change.path);
        let note = match (&change.before, &change.after) {
            (None, _) => " (new)",
            (_, None) => " (deleted)",
            _ => "",
        };
        lines.push((LineKind::File, format!("{}{note}", name.display())));
        file_lines(change, &mut lines);
    }

    lines
}

fn file_lines(change: &FileChange, lines: &mut Vec<(LineKind, String)>) {
    let before = change.before.as_deref().unwrap_or_default();
    let after = change.after.as_deref().unwrap_or_default();
    let diff = TextDiff::from_lines(before, after);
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
