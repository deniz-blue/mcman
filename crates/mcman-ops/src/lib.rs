pub mod broken;
pub mod check;
pub mod concurrency;
pub mod context;
pub mod diff;
pub mod editing;
pub mod export;
pub mod install;
pub mod package_cache;
pub mod play;
pub mod project;
pub mod pull;
pub mod resolve;
pub mod target_file;

pub(crate) fn with_causes(report: &miette::Report) -> String {
    let causes: Vec<String> = report.chain().map(ToString::to_string).collect();
    causes.join(": ")
}
