use std::{
    fmt,
    io::{stdin, stdout, IsTerminal},
    path::Path,
};

use clap::Args;
use inquire::{InquireError, MultiSelect};
use mcman_ops::pull::{
    apply::apply_changes, cache::ChangeCache, change::Change, find_changes, BuiltFolder,
    FolderChanges,
};
use mcman_output::TaskReporter;
use mcman_resolve::project::Project;
use miette::{IntoDiagnostic, Result};

use crate::cli::{manifest::load, open_context, stdout::print_stdout, ManifestArgs};

const LONGEST_PROMPT: usize = 15;

#[derive(Debug, Args)]
pub struct PullArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// The built target whose folder you changed
    pub target: String,
    /// Changes to take, by their path in the folder
    pub files: Vec<String>,
    /// Take every change that doesn't overwrite or remove something in use
    #[arg(long, conflicts_with = "files")]
    pub all: bool,
    /// List the changes and take nothing
    #[arg(long)]
    pub dry_run: bool,
}

struct ChangeChoice(Change);

impl fmt::Display for ChangeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&line(&self.0))
    }
}

impl PullArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let project = load(&self.manifest).await?;
        let ctx = open_context(store).await?;
        let built = BuiltFolder::of_target(&project, &self.target).await?;
        let cache = ChangeCache::default();
        let found = find_changes(&ctx, &project, &built, &cache, &TaskReporter::open()).await?;

        if found.changes.is_empty() {
            return print_stdout(&format!(
                "Nothing to pull from {}.\n",
                shown(&project, &found)
            ));
        }

        let Some(taken) = self.choose_or_list(&project, &found)? else {
            return Ok(());
        };

        let mut report = match (taken.is_empty(), self.dry_run) {
            (true, _) => "Nothing taken.\n".to_owned(),
            (false, true) => section("Would take:", &taken),
            (false, false) => {
                apply_changes(&ctx, &project, &found, &taken).await?;

                section("Taken into the project:", &taken)
            }
        };
        if self.all {
            let left: Vec<Change> = found
                .changes
                .iter()
                .filter(|change| !change.is_taken_with_all())
                .cloned()
                .collect();
            report.push_str(&section("Left alone:", &left));
        }

        print_stdout(&report)
    }

    fn choose_or_list(
        &self,
        project: &Project,
        found: &FolderChanges,
    ) -> Result<Option<Vec<Change>>> {
        if !self.files.is_empty() {
            return found.named(&self.files).map(Some);
        }
        if self.all {
            let all = found
                .changes
                .iter()
                .filter(|change| change.is_taken_with_all())
                .cloned()
                .collect();

            return Ok(Some(all));
        }

        let asks = !self.dry_run && stdin().is_terminal() && stdout().is_terminal();
        if asks && found.changes.iter().any(Change::can_be_taken) {
            return ask(project, found);
        }

        print_stdout(&listing(project, found))?;

        Ok(None)
    }
}

fn ask(project: &Project, found: &FolderChanges) -> Result<Option<Vec<Change>>> {
    let (choices, by_hand): (Vec<Change>, Vec<Change>) = found
        .changes
        .iter()
        .cloned()
        .partition(Change::can_be_taken);
    print_stdout(&section("Change these yourself:", &by_hand))?;

    let picked: Vec<usize> = choices
        .iter()
        .enumerate()
        .filter(|(_, change)| change.is_picked_by_default)
        .map(|(index, _)| index)
        .collect();
    let question = format!("Take which from {}?", shown(project, found));
    let answer = MultiSelect::new(&question, choices.into_iter().map(ChangeChoice).collect())
        .with_default(&picked)
        .with_page_size(LONGEST_PROMPT)
        .with_formatter(&|chosen| format!("{} chosen", chosen.len()))
        .prompt();

    match answer {
        Ok(chosen) => Ok(Some(chosen.into_iter().map(|choice| choice.0).collect())),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => {
            Ok(Some(Vec::new()))
        }
        Err(error) => Err(error).into_diagnostic(),
    }
}

fn listing(project: &Project, found: &FolderChanges) -> String {
    let (picked, rest): (Vec<Change>, Vec<Change>) = found
        .changes
        .iter()
        .cloned()
        .partition(|change| change.is_picked_by_default);
    let (rest, by_hand): (Vec<Change>, Vec<Change>) =
        rest.into_iter().partition(Change::can_be_taken);
    let mut listing = format!("Changes in {}:\n\n", shown(project, found));

    listing.push_str(&section("Picked:", &picked));
    listing.push_str(&section("Not picked unless you choose them:", &rest));
    listing.push_str(&section("Change these yourself:", &by_hand));

    listing
}

fn section(title: &str, changes: &[Change]) -> String {
    if changes.is_empty() {
        return String::new();
    }
    let lines: String = changes
        .iter()
        .map(|change| format!("  {}\n", line(change)))
        .collect();

    format!("{title}\n{lines}\n")
}

fn line(change: &Change) -> String {
    format!("{:<11}  {change}", change.event)
}

fn shown(project: &Project, found: &FolderChanges) -> String {
    let inside = found.folder().strip_prefix(project.directory()).ok();

    match inside.filter(|path| !path.as_os_str().is_empty()) {
        Some(path) => path.display().to_string(),
        None => found.folder().display().to_string(),
    }
}
