use std::path::Path;

use mcman_edit::PackDocument;
use mcman_editing::{
    open::{open_pack, OpenPack},
    save::{plan_save, write_pack, LockProblem, SavePlan},
    save_as,
};
use mcman_ops::convert::pack_file::{pack_at, PackFile};
use mcman_output::TaskReporter;
use mcman_resolve::{broken::BrokenEntrySummary, context::AppContext};
use miette::miette;

use crate::{
    app::{pages::DiffPage, AfterSaving, App, Page, SAVING},
    icons::Icon,
    worker::message,
};

impl App {
    pub(crate) fn save(&mut self, then: Option<AfterSaving>) {
        if self.jobs.busy.is_some() {
            return;
        }
        if !self.is_unsaved() {
            self.ui.say(Icon::Done, "nothing to save");
            return;
        }
        self.jobs.after_saving = then;
        self.jobs.busy = Some("preparing");
        let file = self.pack.file.clone();
        let document = self.pack.document.duplicate();
        self.jobs.ask_then(
            move |ctx| async move {
                plan_save(&ctx, &file, document.as_ref())
                    .await
                    .map_err(message)
            },
            App::save_planned,
        );
    }

    pub(crate) fn confirm_save(&mut self) {
        if !matches!(self.page(), Some(Page::Diff(_))) {
            return;
        }
        if let Some(Page::Diff(shown)) = self.pages.pop() {
            let DiffPage { plan, .. } = *shown;
            self.jobs.busy = Some(SAVING);
            self.jobs.lock_problem = plan.lock_problem.clone();
            let file = self.pack.file.clone();
            self.jobs.ask_then(
                move |_| async move { write_and_open(file, plan).await.map_err(message) },
                App::written,
            );
        }
    }

    pub(crate) fn save_under_the_typed_name(&mut self) {
        if self.jobs.busy.is_some() {
            return;
        }
        let Some(Page::SaveAs(page)) = self.pages.last_mut() else {
            return;
        };
        let Some(output) = page.output_to_write(&self.pack) else {
            return;
        };
        self.jobs.busy = Some(SAVING);
        let file = self.pack.file.clone();
        let document = self.pack.document.duplicate();
        let target = output.clone();
        self.jobs.ask_then(
            move |ctx| async move {
                save_and_open_as(&ctx, &file, document.as_ref(), &target)
                    .await
                    .map_err(message)
            },
            move |app, saved| app.saved_as(&output, saved),
        );
    }

    fn save_planned(&mut self, planned: Result<SavePlan, String>) {
        self.jobs.busy = None;
        match planned {
            Ok(plan) if plan.changes.is_empty() => {
                let then = self.jobs.after_saving.take();
                match plan.lock_problem {
                    Some(problem) => {
                        let lines = lines_about(&problem, self.ui.most_entries_in_a_notice());
                        self.ui.complain(lines.join("\n"));
                    }
                    None if matches!(then, Some(AfterSaving::Quit)) => self.ui.quit(),
                    None => self.ui.say(Icon::Done, "nothing to save"),
                }
            }
            Ok(plan) if self.is_on_tree() && !self.ui.asking_to_quit => {
                self.tree.typing_filter = false;
                self.open_page(Page::Diff(Box::new(DiffPage { plan, scroll: 0 })));
                if !self.ui.settings.preview_before_saving {
                    self.confirm_save();
                }
            }
            Ok(_) => self.jobs.after_saving = None,
            Err(error) => {
                self.jobs.after_saving = None;
                self.ui.complain(error);
            }
        }
    }

    fn written(&mut self, saved: Result<OpenPack, String>) {
        self.jobs.busy = None;
        match saved {
            Ok(pack) => {
                self.reopened(pack);
                self.carry_on_after_saving();
            }
            Err(error) => {
                self.jobs.after_saving = None;
                self.ui.complain(error);
            }
        }
    }

    fn saved_as(&mut self, output: &Path, saved: Result<OpenPack, String>) {
        self.jobs.busy = None;
        match saved {
            Ok(pack) => {
                self.pack.file = pack.file.clone();
                self.adopt(pack);
                self.ui
                    .say(Icon::Done, &format!("saved as {}", output.display()));
            }
            Err(error) => self.ui.complain(error),
        }
    }

    fn reopened(&mut self, pack: OpenPack) {
        self.adopt(pack);
        match self.jobs.lock_problem.take() {
            Some(problem) => {
                let lines = lines_about(&problem, self.ui.most_entries_in_a_notice());
                self.ui.complain(format!("saved, but {}", lines.join("\n")));
            }
            None => self.ui.say(Icon::Done, "saved"),
        }
    }
}

async fn write_and_open(file: PackFile, plan: SavePlan) -> miette::Result<OpenPack> {
    write_pack(&file, &plan.changes).await?;
    open_pack(file)
}

async fn save_and_open_as(
    ctx: &AppContext,
    file: &PackFile,
    document: &dyn PackDocument,
    output: &Path,
) -> miette::Result<OpenPack> {
    save_as::write(ctx, file, document, output, &TaskReporter::silent()).await?;
    let saved = pack_at(output)
        .ok_or_else(|| miette!("`{}` was written but does not open", output.display()))?;

    open_pack(saved)
}

pub(crate) fn lines_about(problem: &LockProblem, most_entries: usize) -> Vec<String> {
    let entries = match problem {
        LockProblem::LockfileNotUpdated(reason) => {
            return vec![format!("mcman.lock not updated: {reason}")]
        }
        LockProblem::EntriesNotLocked(entries) => entries,
    };

    let mut lines = vec!["not in mcman.lock:".to_owned()];
    let listed = entries.iter().take(most_entries);
    lines.extend(listed.map(|entry| format!("  {}", described(entry))));
    if entries.len() > most_entries {
        lines.push(format!("  and {} more", entries.len() - most_entries));
    }

    let mut helps: Vec<&str> = Vec::new();
    for help in entries.iter().filter_map(|entry| entry.help.as_deref()) {
        if !helps.contains(&help) {
            helps.push(help);
        }
    }
    lines.extend(helps.into_iter().map(|help| format!("  {help}")));

    lines
}

fn described(entry: &BrokenEntrySummary) -> String {
    if entry.reason.starts_with(&format!("`{}`", entry.name)) {
        entry.reason.clone()
    } else {
        format!("{}: {}", entry.name, entry.reason)
    }
}
