use mcman_edit::Entry;
use mcman_ops::editing::{DatedRelease, FilePreview, Found, OpenPack, SavePlan};

use crate::{
    app::{App, Page},
    icons::Icon,
    worker::Reply,
};

impl App {
    pub fn on_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Crashed(message) => {
                self.busy = None;
                self.quick_add = None;
                self.complain(format!(
                    "that failed unexpectedly, your changes are still here: {message}"
                ));
            }
            Reply::LookedUp(Ok(projects)) => {
                self.projects.extend(projects);
                self.redraw_disk();
            }
            Reply::LookedUp(Err(error)) => self.complain(error),
            Reply::Found(generation, found) => self.on_found(generation, found),
            Reply::Planned(generation, planned) => self.planned(generation, planned),
            Reply::Releases(project, found) => self.on_releases(&project, found),
            Reply::ProjectPage(request, page) => self.project_arrived(&request, page),
            Reply::Picture(key, painted) => self.pictures.arrived(key, painted),
            Reply::Listed(folder, items) => self.listed(folder, items),
            Reply::Counted(folder, count) => self.counted(folder, count),
            Reply::Previewed(path, content) => self.on_previewed(&path, content),
            Reply::SavePlanned(planned) => self.on_save_planned(planned),
            Reply::Saved(saved) => {
                self.busy = None;
                match saved {
                    Ok(pack) => self.reopened(pack),
                    Err(error) => self.complain(error),
                }
            }
        }
    }

    fn on_found(&mut self, generation: u64, found: Result<Vec<Found>, String>) {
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
            Page::Add(add) if add.opens_the_only_result
                && add.results.generation == generation
                && add.results.found.len() == 1
        );
        if opens_at_once {
            self.open_result(false);
        }
    }

    fn on_previewed(&mut self, path: &std::path::Path, content: Result<FilePreview, String>) {
        let waiting = self.pages.iter_mut().find_map(|page| match page {
            Page::Preview(preview) if preview.path == path => Some(preview),
            _ => None,
        });
        if let Some(preview) = waiting {
            preview.content = Some(content);
        }
    }

    fn on_save_planned(&mut self, planned: Result<SavePlan, String>) {
        self.busy = None;
        match planned {
            Ok(plan) if plan.changes.is_empty() => match plan.lock_problem {
                Some(problem) => self.complain(not_locked(&problem)),
                None => self.say(Icon::Done, "nothing to save"),
            },
            Ok(plan) if self.is_on_tree() && !self.asking_to_quit => {
                self.typing_filter = false;
                self.open_page(Page::Diff { plan, scroll: 0 });
                if !self.settings.preview_before_saving {
                    self.confirm_save();
                }
            }
            Ok(_) => {}
            Err(error) => self.complain(error),
        }
    }

    fn on_releases(&mut self, project: &str, found: Result<Vec<DatedRelease>, String>) {
        let entries = &self.entries;
        let waiting = self.pages.iter_mut().find_map(|page| {
            let Page::Details(details) = page else {
                return None;
            };
            let is_shown = Entry::find(entries, &details.id)
                .and_then(|entry| entry.modrinth)
                .is_some_and(|modrinth| modrinth.project == project);

            is_shown.then_some(details)
        });
        let Some(details) = waiting else {
            return;
        };
        match found {
            Ok(releases) => details.releases = Some(releases),
            Err(error) => {
                details.releases = Some(Vec::new());
                self.complain(error);
            }
        }
    }

    fn reopened(&mut self, pack: OpenPack) {
        self.document = pack.document;
        self.locked = pack.locked;
        self.history.clear();
        self.marks.clear();
        self.back_to(0);
        self.held = None;
        self.reread();
        match self.lock_problem.take() {
            Some(problem) => self.complain(format!("saved, but {}", not_locked(&problem))),
            None => self.say(Icon::Done, "saved"),
        }
    }
}

pub(crate) fn not_locked(problem: &str) -> String {
    format!("mcman.lock not updated: {problem}")
}
