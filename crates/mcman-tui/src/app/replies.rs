use std::path::Path;

use mcman_editing::{
    find::SearchResult,
    open::OpenPack,
    save::{LockProblem, SavePlan},
};
use mcman_resolve::broken::BrokenEntrySummary;

use crate::{
    app::{pages::DiffPage, AfterSaving, App, Page},
    file_preview::{FilePreview, PreviewedFile},
    icons::Icon,
    worker::Reply,
};

impl App {
    pub fn on_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Crashed(message) => {
                self.jobs.busy = None;
                self.jobs.quick_add = None;
                self.jobs.after_saving = None;
                if let Some(session) = self.session_mut() {
                    session.forget_what_was_asked_for();
                }
                self.ui.complain(format!(
                    "that failed unexpectedly, your changes are still here: {message}"
                ));
            }
            Reply::LookedUp(Ok(projects)) => {
                self.pack.looked_up.versions.extend(projects);
                self.redraw_disk();
            }
            Reply::LookedUp(Err(error)) | Reply::FilesIdentified(Err(error)) => {
                self.ui.complain(error);
            }
            Reply::FilesIdentified(Ok(found)) => self.files_identified(found),
            Reply::Described(descriptions) => {
                for key in descriptions.keys() {
                    self.pack.looked_up.lookups.remove(key);
                }
                self.pack.looked_up.descriptions.extend(descriptions);
                self.redraw_disk();
            }
            Reply::Found(generation, found) => self.on_found(generation, found),
            Reply::Planned(generation, planned) => self.planned(generation, planned),
            Reply::ProjectPage(request, page) => self.project_arrived(&request, &page),
            Reply::Picture(key, painted) => self.ui.pictures.arrived(key, painted),
            Reply::PlatformVersions(wanted, found) => self.versions_listed(&wanted, &found),
            Reply::Listed(folder, items) => self.listed(folder, items),
            Reply::Counted(folder, count) => self.pack.disk.counted(folder, count),
            Reply::Sized(file, size) => self.sized(file, size),
            Reply::Previewed(file, content) => self.on_previewed(&file, content),
            Reply::Downloaded(saved) => self.downloaded(saved),
            Reply::SavePlanned(planned) => self.on_save_planned(planned),
            Reply::Saved(saved) => {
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
            Reply::Play(generation, reply) => self.play_answered(generation, reply),
            Reply::Built(target, built) => self.built(&target, built),
            Reply::Checked(checked) => self.checked(checked),
            Reply::SavedAs(output, saved) => self.saved_as(&output, saved),
            Reply::Reloaded(reloaded) => self.reloaded(reloaded),
            Reply::LockfileRead(locked) => self.lockfile_read(locked),
        }
    }

    fn on_found(&mut self, generation: u64, found: Result<Vec<SearchResult>, String>) {
        let waiting = self.pages.iter_mut().find_map(|page| {
            let results = match page {
                Page::Add(add) => &mut add.results,
                Page::Choose(choose) => &mut choose.results,
                _ => return None,
            };

            (results.generation == generation).then_some(results)
        });
        let Some(results) = waiting else {
            return;
        };
        results.searching = false;
        results.selected = 0;
        match found {
            Ok(found) => {
                results.found = found;
                results.problem = None;
            }
            Err(error) => {
                results.found.clear();
                results.problem = Some(error);
            }
        }
        let opens_at_once = matches!(
            self.page(),
            Some(Page::Add(add)) if add.opens_the_only_result
                && add.results.generation == generation
                && add.results.found.len() == 1
        );
        if opens_at_once {
            self.open_result(false);
        }
    }

    fn on_previewed(&mut self, file: &PreviewedFile, content: Result<FilePreview, String>) {
        let waiting = self.pages.iter_mut().find_map(|page| match page {
            Page::Preview(preview) if preview.file == *file => Some(preview),
            _ => None,
        });
        if let Some(preview) = waiting {
            preview.content = Some(content);
        }
    }

    fn on_save_planned(&mut self, planned: Result<SavePlan, String>) {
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

    fn reloaded(&mut self, reloaded: Result<OpenPack, String>) {
        self.jobs.busy = None;
        match reloaded {
            Ok(pack) => {
                self.adopt(pack);
                self.ui.say(Icon::Done, "reloaded");
            }
            Err(error) => self.ui.complain(error),
        }
    }

    fn adopt(&mut self, pack: OpenPack) {
        self.back_to(0);
        self.replace_the_pack(pack);
    }

    pub(crate) fn replace_the_pack(&mut self, pack: OpenPack) {
        self.pack.document = pack.document;
        self.pack.locked = pack.locked;
        self.pack.history.clear();
        self.tree.marks.clear();
        self.tree.held = None;
        self.ui.value_menu = None;
        self.pack.disk.forget_what_was_read();
        self.identify_files();
        self.reread();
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
