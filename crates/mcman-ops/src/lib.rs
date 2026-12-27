pub mod broken;
pub mod check;
pub mod concurrency;
pub mod context;
pub mod convert;
pub mod diff;
pub mod editing;
pub mod export;
pub mod install;
pub mod package_cache;
pub mod play;
pub mod project;
pub mod publish;
pub mod pull;
pub mod resolve;
pub mod target_file;

pub(crate) fn bracketed_unless_all(users: &[&str], target_count: usize) -> Option<String> {
    (users.len() < target_count).then(|| format!("({})", users.join(", ")))
}

pub(crate) fn after_a_warning(users: &[&str], target_count: usize) -> String {
    bracketed_unless_all(users, target_count)
        .map(|names| format!(" {names}"))
        .unwrap_or_default()
}

pub(crate) fn with_causes(report: &miette::Report) -> String {
    let causes: Vec<String> = report.chain().map(ToString::to_string).collect();
    causes.join(": ")
}
