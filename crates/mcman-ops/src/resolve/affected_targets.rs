pub(crate) fn bracketed_unless_all(users: &[&str], target_count: usize) -> Option<String> {
    (users.len() < target_count).then(|| format!("({})", users.join(", ")))
}

pub(crate) fn after_a_warning(users: &[&str], target_count: usize) -> String {
    bracketed_unless_all(users, target_count)
        .map(|names| format!(" {names}"))
        .unwrap_or_default()
}
