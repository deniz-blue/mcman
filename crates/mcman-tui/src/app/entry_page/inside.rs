use mcman_edit::Entry;

const COUNTED: [(&str, &str); 7] = [
    ("addon", "use"),
    ("include", "include"),
    ("folder", "dir"),
    ("group", "group"),
    ("target", "target"),
    ("platform", "platform"),
    ("package", "package"),
];

fn count(entry: &Entry, node: &str) -> usize {
    if entry.is_copied_folder() {
        return 0;
    }

    entry
        .children
        .iter()
        .map(|child| usize::from(child.node_name() == node) + count(child, node))
        .sum()
}

pub(crate) fn contents_summary(entry: &Entry) -> Option<String> {
    let mut parts: Vec<String> = COUNTED
        .iter()
        .filter_map(|(word, node)| match count(entry, node) {
            0 => None,
            1 => Some(format!("1 {word}")),
            several => Some(format!("{several} {word}s")),
        })
        .collect();
    let last = parts.pop()?;

    Some(if parts.is_empty() {
        last
    } else {
        format!("{} and {last}", parts.join(", "))
    })
}
