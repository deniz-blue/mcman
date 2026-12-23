use mcman_ops::editing::{DatedRelease, OpenPack};

use crate::{
    app::{App, Mode},
    icons::Icon,
    worker::Reply,
};

impl App {
    pub fn on_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Crashed(message) => {
                self.busy = None;
                self.complain(format!(
                    "that failed unexpectedly, your changes are still here: {message}"
                ));
            }
            Reply::LookedUp(Ok(projects)) => {
                self.projects.extend(projects);
                self.redraw_disk();
            }
            Reply::LookedUp(Err(error)) => self.complain(error),
            Reply::Found(generation, found) => {
                let Mode::Add(window) = &mut self.mode else {
                    return;
                };
                if window.generation != generation {
                    return;
                }
                window.searching = false;
                match found {
                    Ok(found) => {
                        window.found = found;
                        window.selected = 0;
                        window.problem = None;
                    }
                    Err(error) => {
                        window.found.clear();
                        window.problem = Some(error);
                    }
                }
            }
            Reply::Planned(planned) => {
                self.busy = None;
                match planned {
                    Ok(addition) => self.add(addition),
                    Err(error) => {
                        self.adding = None;
                        self.complain(error);
                    }
                }
            }
            Reply::Releases(project, found) => self.on_releases(&project, found),
            Reply::Listed(folder, items) => self.listed(folder, items),
            Reply::Counted(folder, count) => self.counted(folder, count),
            Reply::Previewed(path, content) => {
                if let Mode::Preview(preview) = &mut self.mode {
                    if preview.path == path {
                        preview.content = Some(content);
                    }
                }
            }
            Reply::SavePlanned(planned) => {
                self.busy = None;
                match planned {
                    Ok(plan) if plan.changes.is_empty() => match plan.lock_problem {
                        Some(problem) => self.complain(not_locked(&problem)),
                        None => self.say(Icon::Done, "nothing to save"),
                    },
                    Ok(plan) if matches!(self.mode, Mode::Tree) => {
                        self.mode = Mode::Diff { plan, scroll: 0 };
                        if !self.settings.preview_before_saving {
                            self.confirm_save();
                        }
                    }
                    Ok(_) => {}
                    Err(error) => self.complain(error),
                }
            }
            Reply::Saved(saved) => {
                self.busy = None;
                match saved {
                    Ok(pack) => self.reopened(pack),
                    Err(error) => self.complain(error),
                }
            }
        }
    }

    fn on_releases(&mut self, project: &str, found: Result<Vec<DatedRelease>, String>) {
        let Mode::Details(details) = &mut self.mode else {
            return;
        };
        let shown = mcman_edit::Entry::find(&self.entries, &details.id)
            .and_then(|entry| entry.modrinth)
            .is_some_and(|modrinth| modrinth.project == project);
        if !shown {
            return;
        }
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
