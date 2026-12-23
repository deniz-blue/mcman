use mcman_edit::{Edit, Release};
use mcman_ops::editing::{Candidate, Found, Then};

use crate::app::{App, ProjectView, Section};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverviewRow {
    Add,
    Download,
    Open(Section, usize),
}

impl App {
    pub(crate) fn overview_rows(&self, view: &ProjectView) -> Vec<OverviewRow> {
        let action = match self.is_browsing() {
            true => self
                .release_to_download(view)
                .map(|_| OverviewRow::Download),
            false => self.can_add(view).then_some(OverviewRow::Add),
        };
        let sections = self.sections(view).into_iter();
        let sections = sections.map(|(section, count)| OverviewRow::Open(section, count));

        action.into_iter().chain(sections).collect()
    }

    pub(crate) fn can_add(&self, view: &ProjectView) -> bool {
        let is_to_add = !self.is_browsing() && view.found.is_some();

        is_to_add && view.loaded().is_some() && self.entry_shown(view).is_none()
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

    fn candidate_of(view: &ProjectView, picked: Option<Release>) -> Option<(Found, Candidate)> {
        let found = view.found.as_ref()?;
        let Then::Add(mut candidate) = found.then.clone() else {
            return None;
        };
        let number = picked
            .as_ref()
            .map(|release| release.version_number.clone());
        let file_id = picked.map(|release| release.version_id);
        match &mut candidate {
            Candidate::Modrinth { version, .. } | Candidate::Hangar { version, .. } => {
                *version = number.or(version.take());
            }
            Candidate::CurseForge { file, .. } => *file = file_id.or(file.take()),
            _ => {}
        }

        Some((found.clone(), candidate))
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
        let Some((found, candidate)) = Self::candidate_of(view, picked) else {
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

    fn download_listed_release(&mut self) {
        let release = self.project().and_then(|view| {
            let release = view.loaded()?.releases.get(view.selected)?;

            Some(release.clone())
        });
        if let Some(release) = release {
            self.download(&release);
        }
    }

    fn download_offered_release(&mut self) {
        let release = self
            .project()
            .and_then(|view| self.release_to_download(view).cloned());
        if let Some(release) = release {
            self.download(&release);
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

    pub(crate) fn act_on_project_row(&mut self) {
        let Some(view) = self.project() else {
            return;
        };
        match view.section {
            Section::Overview => match self.overview_rows(view).get(view.selected) {
                Some(OverviewRow::Add) => self.add_project(None),
                Some(OverviewRow::Download) => self.download_offered_release(),
                Some(OverviewRow::Open(section, _)) => self.open_section(*section),
                None => {}
            },
            Section::Versions if self.is_browsing() => self.download_listed_release(),
            Section::Versions => self.take_release(),
            Section::Links => self.open_listed_link(),
            Section::Gallery => {}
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
