use mcman_edit::{Entry, PackHeader};
use mcman_editing::{
    find::{GitHubListing, NextStep, SearchResult},
    project_page::PageRequest,
};
use mcman_model::{addons::AddonSource, project_kind::ProjectKind};

use crate::app::{
    pack::KnownPack,
    project::{has_a_page, project_of},
    App, Page, ProjectFocus, ProjectView, Tab,
};

fn project_of_result(found: &SearchResult) -> Option<AddonSource> {
    match &found.next_step {
        NextStep::Add(AddonSource::GitHub(_)) => None,
        NextStep::Add(addon) => Some(addon.clone()).filter(has_a_page),
        NextStep::Open(GitHubListing::Releases(addon)) => Some(AddonSource::GitHub(addon.clone())),
        NextStep::Open(GitHubListing::Assets { .. })
        | NextStep::Type(_)
        | NextStep::Download(_) => None,
    }
}

impl ProjectView {
    pub(super) fn of_entry(pack: &KnownPack, entry: &Entry) -> Option<Self> {
        let addon = project_of(entry)?;
        let loader = entry
            .modrinth()
            .and_then(|modrinth| modrinth.loader.clone());
        let header = pack.header_of(Some(entry));
        let loaders = match loader {
            Some(loader) => vec![loader],
            None => header.loaders.clone(),
        };
        let kind = ProjectKind::in_folder(&entry.folder, &header.loaders);
        let request = page_request(addon, kind, loaders, &header);
        let mut view = Self::new(request, pack.looked_up.title(entry));
        view.opened_from = Some(entry.id.clone());

        Some(view)
    }
}

impl App {
    fn open_project(&mut self, mut view: ProjectView) {
        self.jobs.ask_for_the_page(&mut view);
        self.open_page(Page::Project(Box::new(view)));
    }

    pub(crate) fn open_project_of_entry(&mut self, entry: &Entry) -> bool {
        let Some(view) = ProjectView::of_entry(&self.pack, entry) else {
            return false;
        };
        self.open_project(view);

        true
    }

    pub(crate) fn open_versions_of_entry(&mut self, entry: &Entry) {
        if let Some(mut view) = ProjectView::of_entry(&self.pack, entry) {
            view.tab = Tab::Versions;
            view.picks_a_version = true;
            view.focus = ProjectFocus::Body;
            self.open_project(view);
        }
    }

    pub(crate) fn view_of_result(&self, found: &SearchResult) -> Option<ProjectView> {
        let addon = project_of_result(found)?;
        let header = self.header_here();
        let kind = self.kind_being_added();
        let loaders = kind.loaders(&header.loaders);
        let request = page_request(&addon, kind, loaders, &header);
        let mut view = ProjectView::new(request, found.title.clone());
        view.found = Some(found.clone());

        Some(view)
    }

    pub(crate) fn open_project_of_result(&mut self, found: &SearchResult) -> bool {
        let Some(view) = self.view_of_result(found) else {
            return false;
        };
        let view = self.with_what_was_kept(view);
        self.open_project(view);

        true
    }

    pub(crate) fn open_page_of(&mut self, addon: &AddonSource) -> bool {
        if !has_a_page(addon) {
            return false;
        }
        let header = self.header_here();
        let loaders = header.loaders.clone();
        let kind = self.kind_being_added();
        let request = page_request(addon, kind, loaders, &header);
        let mut view = ProjectView::new(request, addon.name());
        view.wanted_version = addon.version().map(str::to_owned);
        self.open_project(view);

        true
    }

    fn kind_being_added(&self) -> ProjectKind {
        self.add_page().map_or(ProjectKind::Mod, |add| add.kind)
    }
}

fn page_request(
    addon: &AddonSource,
    kind: ProjectKind,
    loaders: Vec<String>,
    header: &PackHeader,
) -> PageRequest {
    PageRequest {
        source: addon.project_only(),
        kind,
        loaders,
        minecraft: header.minecraft().map(str::to_owned),
    }
}
