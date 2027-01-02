use mcman_edit::{Edit, ProjectVersion, VersionChange};
use mcman_editing::find::NextStep;
use mcman_model::addons::AddonSource;

use crate::app::{pack::KnownPack, App, ProjectView, Tab};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageAction {
    Add,
    Download,
}

impl App {
    pub(crate) fn take_page_action(&mut self) {
        match self.project().and_then(|view| view.action(&self.pack)) {
            Some(PageAction::Add) => self.add_project(None),
            Some(PageAction::Download) => self.download_offered_release(),
            None => {}
        }
    }

    fn at_the_picked_release(
        mut addon: AddonSource,
        picked: Option<ProjectVersion>,
    ) -> AddonSource {
        let number = picked.as_ref().map(|release| release.number.clone());
        let file_id = picked.map(|release| release.id);
        let (version, chosen) = match &mut addon {
            AddonSource::Modrinth(addon) => (&mut addon.version, number),
            AddonSource::Hangar(addon) => (&mut addon.version, number),
            AddonSource::CurseForge(addon) => (&mut addon.version, file_id),
            AddonSource::Spigot(addon) => (&mut addon.version, file_id),
            AddonSource::PaperMc(_)
            | AddonSource::Fabric(_)
            | AddonSource::NeoForge(_)
            | AddonSource::Forge(_)
            | AddonSource::GitHub(_)
            | AddonSource::Maven(_)
            | AddonSource::Download(_)
            | AddonSource::Jenkins(_)
            | AddonSource::BuildTools(_)
            | AddonSource::File(_)
            | AddonSource::Folder(_)
            | AddonSource::Git(_) => return addon,
        };
        *version = chosen.or(version.take());

        addon
    }

    pub(super) fn add_project(&mut self, picked: Option<ProjectVersion>) {
        let Some(view) = self.project() else {
            return;
        };
        if view.entry_shown(&self.pack).is_some() {
            return;
        }
        let source = view.request.source.kind();
        let Some(found) = view.found.clone() else {
            return;
        };
        let addon = match found.next_step.clone() {
            NextStep::Add(addon) => Self::at_the_picked_release(addon, picked),
            NextStep::Open(listing) => return self.open_listing(found.project.title, listing),
            NextStep::Type(_) | NextStep::Download(_) => return,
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
        let Some(release) = view.release_to_use(&self.pack).cloned() else {
            return;
        };
        match view.entry_shown(&self.pack) {
            Some(entry) => {
                let change = if self.pack.document.actions(&entry).update {
                    VersionChange::Update(Box::new(release))
                } else {
                    VersionChange::Pin(Box::new(release))
                };
                self.edit(&Edit::ChangeVersion {
                    id: entry.id,
                    change,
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
            let link = view.loaded()?.project.links.get(view.link)?;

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

impl ProjectView {
    pub(crate) fn action(&self, pack: &KnownPack) -> Option<PageAction> {
        if pack.is_browsing() {
            self.release_to_download().map(|_| PageAction::Download)
        } else {
            self.can_add(pack).then_some(PageAction::Add)
        }
    }

    pub(crate) fn can_add(&self, pack: &KnownPack) -> bool {
        let is_to_add =
            !pack.is_browsing() && self.found.as_ref().is_some_and(|found| found.can_be_added);

        is_to_add && self.loaded().is_some() && self.entry_shown(pack).is_none()
    }

    pub(crate) fn release_to_use(&self, pack: &KnownPack) -> Option<&ProjectVersion> {
        let release = &self.loaded()?.releases.get(self.version)?.version;
        let can_take_it = match self.entry_shown(pack) {
            Some(entry) => {
                let is_held = pack
                    .version_held(&entry)
                    .is_some_and(|held| release.is_written_as(&held));
                let actions = pack.document.actions(&entry);

                !is_held && (actions.update || actions.pin)
            }
            None => self.can_add(pack),
        };

        can_take_it.then_some(release)
    }
}
