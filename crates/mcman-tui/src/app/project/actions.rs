use mcman_edit::{Edit, ReleaseFile};
use mcman_editing::find::{NextStep, SearchResult};
use mcman_model::addons::AddonSource;

use crate::app::{pack::KnownPack, ui::Ui, App, ProjectView, Tab};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageAction {
    Add,
    Download,
}

impl App {
    pub(crate) fn take_page_action(&mut self) {
        match self.project().and_then(|view| self.pack.page_action(view)) {
            Some(PageAction::Add) => self.add_project(None),
            Some(PageAction::Download) => self.download_offered_release(),
            None => {}
        }
    }

    fn addition_of(
        view: &ProjectView,
        picked: Option<ReleaseFile>,
    ) -> Option<(SearchResult, AddonSource)> {
        let found = view.found.as_ref()?;
        let NextStep::Add(mut addon) = found.next_step.clone() else {
            return None;
        };
        let number = picked
            .as_ref()
            .map(|release| release.version_number.clone());
        let file_id = picked.map(|release| release.version_id);
        let (version, chosen) = match &mut addon {
            AddonSource::Modrinth(addon) => (&mut addon.version, number),
            AddonSource::Hangar(addon) => (&mut addon.version, number),
            AddonSource::CurseForge(addon) => (&mut addon.version, file_id),
            AddonSource::Spigot(addon) => (&mut addon.version, file_id),
            _ => return Some((found.clone(), addon)),
        };
        *version = chosen.or(version.take());

        Some((found.clone(), addon))
    }

    pub(super) fn add_project(&mut self, picked: Option<ReleaseFile>) {
        let Some(view) = self.project() else {
            return;
        };
        if self.pack.entry_shown(view).is_some() {
            return;
        }
        if let Some(found) = view.found.clone() {
            if let NextStep::Open(listing) = found.next_step {
                return self.open_listing(found.title, listing);
            }
        }
        let source = view.request.source;
        let Some((found, addon)) = Self::addition_of(view, picked) else {
            return;
        };
        if self.add_page().is_some() {
            return self.ask_to_add(found, addon);
        }
        self.start_adding(source);
        if let Some(add) = self.add_page_mut() {
            add.due = None;
        }
        self.ask_to_add(found, addon);
    }

    fn take_release(&mut self) {
        let Some(view) = self.project() else {
            return;
        };
        let Some(release) = self.pack.release_to_use(view).cloned() else {
            return;
        };
        match self.pack.entry_shown(view) {
            Some(entry) if self.pack.document.actions(&entry).update => {
                self.edit(&Edit::SetVersion {
                    id: entry.id,
                    release,
                });
            }
            Some(entry) => {
                self.edit(&Edit::Pin {
                    id: entry.id,
                    release,
                });
            }
            None => self.add_project(Some(release)),
        }
    }

    fn download_listed_release(&mut self) {
        let release = self.project().and_then(|view| {
            let release = view.loaded()?.releases.get(view.version)?;

            Some(release.clone())
        });
        if let Some(release) = release {
            self.download(&release);
        }
    }

    fn download_offered_release(&mut self) {
        let release = self
            .project()
            .and_then(|view| view.release_to_download().cloned());
        if let Some(release) = release {
            self.download(&release);
        }
    }

    fn open_listed_link(&mut self) {
        let url = self.project().and_then(|view| {
            let link = view.loaded()?.links.get(view.link)?;

            Some(link.url.clone())
        });
        if let Some(url) = url {
            self.ui.open_link(url);
        }
    }

    pub(crate) fn act_on_project_row(&mut self) {
        match self.project().map(|view| view.tab) {
            Some(Tab::Versions) if self.pack.is_browsing() => self.download_listed_release(),
            Some(Tab::Versions) => self.take_release(),
            Some(Tab::Links) => self.open_listed_link(),
            Some(Tab::About | Tab::Gallery) | None => {}
        }
    }

    pub fn take_url_request(&mut self) -> Option<String> {
        self.ui.to_open.url.take()
    }
}

impl KnownPack {
    pub(crate) fn page_action(&self, view: &ProjectView) -> Option<PageAction> {
        if self.is_browsing() {
            view.release_to_download().map(|_| PageAction::Download)
        } else {
            self.can_add(view).then_some(PageAction::Add)
        }
    }

    pub(crate) fn can_add(&self, view: &ProjectView) -> bool {
        let is_to_add =
            !self.is_browsing() && view.found.as_ref().is_some_and(|found| found.can_be_added);

        is_to_add && view.loaded().is_some() && self.entry_shown(view).is_none()
    }

    pub(crate) fn release_to_use<'a>(&self, view: &'a ProjectView) -> Option<&'a ReleaseFile> {
        let release = &view.loaded()?.releases.get(view.version)?.dated.release;
        let can_take_it = match self.entry_shown(view) {
            Some(entry) => {
                let is_held = self.version_held(&entry).is_some_and(|held| {
                    held == release.version_number || held == release.version_id
                });

                let actions = self.document.actions(&entry);

                !is_held && (actions.update || actions.pin)
            }
            None => self.can_add(view),
        };

        can_take_it.then_some(release)
    }
}

impl Ui {
    pub(crate) fn open_link(&mut self, url: String) {
        let is_web = ["https://", "http://"]
            .iter()
            .any(|start| url.starts_with(start));
        if is_web {
            self.to_open.url = Some(url);
        } else {
            self.complain(format!("only web links open from here, not {url}"));
        }
    }
}
