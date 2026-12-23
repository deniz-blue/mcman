use mcman_edit::{Entry, EntryKind};

const COUNTED: [(&str, &[EntryKind]); 7] = [
    (
        "addon",
        &[EntryKind::Addon, EntryKind::CopiedFolder, EntryKind::File],
    ),
    ("include", &[EntryKind::Include]),
    ("folder", &[EntryKind::Directory]),
    ("group", &[EntryKind::Group]),
    ("target", &[EntryKind::Target]),
    ("platform", &[EntryKind::Platform]),
    ("package", &[EntryKind::Package]),
];

fn count(entry: &Entry, kinds: &[EntryKind]) -> usize {
    if entry.kind == EntryKind::CopiedFolder {
        return 0;
    }

    entry
        .children
        .iter()
        .filter(|child| !child.kind.is_on_disk())
        .map(|child| usize::from(kinds.contains(&child.kind)) + count(child, kinds))
        .sum()
}

pub(crate) fn contents_summary(entry: &Entry) -> Option<String> {
    let mut parts: Vec<String> = COUNTED
        .iter()
        .filter_map(|(word, kinds)| match count(entry, kinds) {
            0 => None,
            1 => Some(format!("1 {word}")),
            several => Some(format!("{several} {word}s")),
        })
        .collect();
    let last = parts.pop()?;

    Some(match parts.is_empty() {
        true => last,
        false => format!("{} and {last}", parts.join(", ")),
    })
}
