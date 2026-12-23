use mcman_edit::{Edit, Entry, Release};
use mcman_ops::editing::{Candidate, Found, SourceKind, Then};

use crate::app::{App, Needed, ProjectView, Tab};

impl App {
    pub(crate) fn can_add(&self, view: &ProjectView) -> bool {
        let can_be_named = view.found.is_some()
            || matches!(
                view.request.source,
                SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar
            );

        can_be_named && view.loaded().is_some() && self.entry_shown(view).is_none()
    }

    pub(crate) fn can_change_version(&self, view: &ProjectView, entry: &Entry) -> bool {
        let others = view.loaded().is_some_and(|page| page.releases.len() > 1);

        others && (entry.actions.update || entry.actions.pin)
    }

    pub(crate) fn release_to_use<'a>(&self, view: &'a ProjectView) -> Option<&'a Release> {
        let release = &view.loaded()?.releases.get(view.selected)?.dated.release;
        let can_take_it = match self.entry_shown(view) {
            Some(entry) => {
                let is_held = self.version_held(&entry).is_some_and(|held| {
                    held == release.version_number || held == release.version_id
                });

                !is_held && (entry.actions.update || entry.actions.pin)
            }
            None => self.can_add(view),
        };

        can_take_it.then_some(release)
    }

    fn candidate_of(
        &self,
        view: &ProjectView,
        picked: Option<Release>,
    ) -> Option<(Found, Candidate)> {
        let number = picked
            .as_ref()
            .map(|release| release.version_number.clone());
        let file_id = picked.map(|release| release.version_id);
        if let Some(found) = &view.found {
            let Then::Add(mut candidate) = found.then.clone() else {
                return None;
            };
            match &mut candidate {
                Candidate::Modrinth { version, .. } | Candidate::Hangar { version, .. } => {
                    *version = number.or(version.take());
                }
                Candidate::CurseForge { file, .. } => *file = file_id.or(file.take()),
                _ => {}
            }

            return Some((found.clone(), candidate));
        }
        let page = view.loaded()?;
        let candidate = match view.request.source {
            SourceKind::Modrinth => Candidate::Modrinth {
                project: page.id.clone(),
                slug: page.slug.clone(),
                version: number,
            },
            SourceKind::CurseForge => Candidate::CurseForge {
                project_id: page.id.parse().ok()?,
                slug: page.slug.clone(),
                title: page.title.clone(),
                file: file_id,
            },
            SourceKind::Hangar => Candidate::Hangar {
                project: page.slug.clone(),
                version: number,
            },
            _ => return None,
        };
        let found = Found::new(page.title.clone(), Then::Add(candidate.clone()));

        Some((found, candidate))
    }

    pub(super) fn add_project(&mut self, picked: Option<Release>) {
        let Some(view) = self.project() else {
            return;
        };
        if self.entry_shown(view).is_some() {
            return;
        }
        if let Some(found) = view.found.clone() {
            if let Then::Open(drill) = found.then {
                return self.drill_into(found.title, drill);
            }
        }
        let Some((found, candidate)) = self.candidate_of(view, picked) else {
            return;
        };
        if self.add_page().is_some() {
            return self.ask_to_add(found, candidate);
        }
        self.start_adding();
        if let Some(add) = self.add_page_mut() {
            add.due = None;
        }
        self.ask_to_add(found, candidate);
    }

    pub(super) fn update_project(&mut self) {
        let Some(entry) = self.project().and_then(|view| self.entry_shown(view)) else {
            return;
        };
        if let Some(release) = self.newer(&entry).filter(|_| entry.actions.update) {
            self.edit(Edit::SetVersion {
                id: entry.id,
                release,
            });
        }
    }

    pub(super) fn remove_project(&mut self) {
        let Some(entry) = self.project().and_then(|view| self.entry_shown(view)) else {
            return;
        };
        if !entry.actions.remove {
            return;
        }
        if let Some(view) = self.project_mut() {
            view.opened_from = None;
        }
        self.edit(Edit::Remove { id: entry.id });
    }

    fn take_release(&mut self) {
        let Some(view) = self.project() else {
            return;
        };
        let Some(release) = self.release_to_use(view).cloned() else {
            return;
        };
        match self.entry_shown(view) {
            Some(entry) if entry.actions.update => {
                self.edit(Edit::SetVersion {
                    id: entry.id,
                    release,
                });
            }
            Some(entry) => {
                self.edit(Edit::Pin {
                    id: entry.id,
                    release,
                });
            }
            None => self.add_project(Some(release)),
        }
    }

    fn open_needed(&mut self) {
        let Some(view) = self.project() else {
            return;
        };
        match self.needed(view).into_iter().nth(view.selected) {
            Some(Needed::Dependency(dependency)) => {
                let request = self.request_for(
                    view.request.source,
                    dependency.project,
                    view.request.loaders.clone(),
                );
                self.open_project(ProjectView::new(request, dependency.title));
            }
            Some(Needed::NeededBy(id, _)) => {
                if let Some(entry) = Entry::find(&self.entries, &id) {
                    self.open_project_of_entry(&entry);
                }
            }
            None => {}
        }
    }

    fn open_listed_link(&mut self) {
        let url = self.project().and_then(|view| {
            let link = view.loaded()?.links.get(view.selected)?;

            Some(link.url.clone())
        });
        if let Some(url) = url {
            self.open_link(url);
        }
    }

    pub(super) fn act_on_tab(&mut self) {
        let Some(view) = self.project() else {
            return;
        };
        match view.tab {
            Tab::About if self.entry_shown(view).is_some() => self.update_project(),
            Tab::About => self.add_project(None),
            Tab::Gallery => {
                if let Some(view) = self.project_mut() {
                    view.is_enlarged = !view.is_enlarged;
                }
            }
            Tab::Versions => self.take_release(),
            Tab::Needs => self.open_needed(),
            Tab::Links => self.open_listed_link(),
        }
    }

    pub(crate) fn open_link(&mut self, url: String) {
        let is_web = ["https://", "http://"]
            .iter()
            .any(|start| url.starts_with(start));
        match is_web {
            true => self.wants_url = Some(url),
            false => self.complain(format!("only web links open from here, not {url}")),
        }
    }

    pub fn take_url_request(&mut self) -> Option<String> {
        self.wants_url.take()
    }
}
