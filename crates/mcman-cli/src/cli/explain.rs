use std::iter::once;

use clap::Args;
use mcman_model::{
    flat::FlatTarget,
    manifest::{Directory, EntryKind},
};
use mcman_ops::project::TargetSelection;
use miette::Result;

use crate::cli::{manifest::load, stdout::print_stdout, ManifestArgs};

#[derive(Debug, Args)]
pub struct ExplainArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// Targets to explain [default: all]
    pub targets: Vec<String>,
}

impl ExplainArgs {
    pub async fn run(self) -> Result<()> {
        let project = load(&self.manifest).await?;
        let targets = TargetSelection::from_names(self.targets).select(&project.flat)?;
        let text: String = targets
            .into_iter()
            .flat_map(target_lines)
            .map(|line| format!("{line}\n"))
            .collect();

        print_stdout(&text)
    }
}

fn target_lines(target: &FlatTarget) -> Vec<String> {
    let scope = &target.scope;
    let entries = scope
        .platforms
        .iter()
        .map(|platform| EntryKind::Platform.label(&platform.value))
        .chain(
            scope
                .runtimes
                .iter()
                .map(|runtime| EntryKind::Runtime.label(&runtime.value)),
        )
        .chain(
            scope
                .includes
                .iter()
                .map(|include| EntryKind::Include.label(&include.value)),
        )
        .chain(scope.directories.iter().flat_map(directory_lines))
        .map(|line| format!("  {line}"));

    once(format!("target {}", target.target.name))
        .chain(entries)
        .collect()
}

fn directory_lines(directory: &Directory) -> Vec<String> {
    let entries = directory
        .addons
        .iter()
        .map(|addon| EntryKind::Use.label(&addon.value))
        .chain(
            directory
                .packages
                .iter()
                .map(|package| EntryKind::Package.label(&package.value)),
        )
        .map(|line| format!("  {line}"));

    once(format!("dir {}", directory.path))
        .chain(entries)
        .collect()
}
