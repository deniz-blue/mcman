use mcman_ops::editing::OpenPack;

use crate::{
    app::{App, Mode},
    worker::Reply,
};

impl App {
    pub fn on_reply(&mut self, reply: Reply) {
        match reply {
            Reply::Crashed(message) => {
                self.busy = None;
                self.status = Some(format!(
                    "that failed unexpectedly, your changes are still here: {message}"
                ));
            }
            Reply::LookedUp(Ok(projects)) => self.projects.extend(projects),
            Reply::LookedUp(Err(error)) => self.status = Some(error),
            Reply::Found(generation, found) => {
                let Mode::Search(search) = &mut self.mode else {
                    return;
                };
                if search.generation != generation {
                    return;
                }
                search.searching = false;
                match found {
                    Ok(hits) => {
                        search.hits = hits;
                        search.selected = 0;
                    }
                    Err(error) => self.status = Some(error),
                }
            }
            Reply::Planned(planned) => {
                self.busy = None;
                match planned {
                    Ok(addition) => self.add(addition),
                    Err(error) => self.status = Some(error),
                }
            }
            Reply::Releases(project, found) => self.on_releases(&project, found),
            Reply::SavePlanned(planned) => {
                self.busy = None;
                match planned {
                    Ok(plan) if plan.changes.is_empty() => {
                        let unlocked = plan.lock_problem.map(|problem| not_locked(&problem));
                        self.status = unlocked.or(Some("nothing to save".to_owned()));
                    }
                    Ok(plan) if matches!(self.mode, Mode::Tree) => {
                        self.mode = Mode::Diff { plan, scroll: 0 };
                    }
                    Ok(_) => {}
                    Err(error) => self.status = Some(error),
                }
            }
            Reply::Saved(saved) => {
                self.busy = None;
                match saved {
                    Ok(pack) => self.reopened(pack),
                    Err(error) => self.status = Some(error),
                }
            }
        }
    }

    fn on_releases(
        &mut self,
        project: &str,
        found: Result<Vec<mcman_ops::editing::DatedRelease>, String>,
    ) {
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
                self.status = Some(error);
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
        self.status = Some(match self.lock_problem.take() {
            Some(problem) => format!("saved, but {}", not_locked(&problem)),
            None => "saved".to_owned(),
        });
    }
}

pub(crate) fn not_locked(problem: &str) -> String {
    format!("mcman.lock not updated: {problem}")
}
