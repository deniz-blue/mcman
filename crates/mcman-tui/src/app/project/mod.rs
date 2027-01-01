mod actions;
mod body;
mod keys;

use std::{rc::Rc, time::Instant};

use mcman_edit::{Entry, EntryId, PackHeader};
use mcman_editing::{
    address::ProjectAddress,
    find::{GitHubListing, NextStep, SearchResult},
    project_page::{PageRelease, PageRequest, ProjectPage},
    releases::ListedChannel,
    source_kind::SourceKind,
};
use mcman_model::addons::AddonSource;
use mcman_model::project_kind::ProjectKind;
use ratatui::{crossterm::event::KeyEvent, layout::Rect, Frame};
use url::Url;

use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        pages::{
            AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest as Asked, PanelShows,
        },
        ui::Ui,
        App, Page,
    },
    markdown::{Bases, MarkdownBlock},
    view::{
        footer::{project_hints, Hints},
        project,
    },
    worker::WorkerRequest,
};

pub(crate) use actions::PageAction;
pub(crate) use body::ROWS_KEPT_FOR_A_LATE_PICTURE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    About,
    Versions,
    Gallery,
    Links,
}

const TABS: [Tab; 4] = [Tab::About, Tab::Versions, Tab::Gallery, Tab::Links];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectFocus {
    Button,
    Tabs,
    Body,
    Elsewhere,
}

pub struct ProjectView {
    pub request: PageRequest,
    pub title: String,
    pub opened_from: Option<EntryId>,
    pub found: Option<SearchResult>,
    pub wanted_version: Option<String>,
    pub page: Option<Result<Box<ProjectPage>, String>>,
    pub tab: Tab,
    pub picks_a_version: bool,
    pub focus: ProjectFocus,
    pub scroll: u16,
    pub version: usize,
    pub link: usize,
    pub picture: usize,
    pub waiting_since: Option<Instant>,
    pub is_body_shown: bool,
    pub is_asked_for: bool,
    pub waits_to_be_opened: bool,
    pub laid_out: Option<(u16, Rc<[MarkdownBlock]>)>,
}

pub(crate) fn bases_of(page: &ProjectPage) -> Bases {
    let address = |written: &Option<String>| Url::parse(written.as_deref()?).ok();

    Bases {
        links: address(&page.relative_links_from),
        pictures: address(&page.relative_pictures_from),
    }
}

pub(crate) fn project_of(entry: &Entry) -> Option<(SourceKind, String)> {
    Some(match entry.addon()? {
        AddonSource::Modrinth(modrinth) => (SourceKind::Modrinth, modrinth.id.clone()),
        AddonSource::CurseForge(addon) => (SourceKind::CurseForge, addon.project.clone()),
        AddonSource::Hangar(_) => (SourceKind::Hangar, entry.name.clone()),
        AddonSource::Spigot(_) => (SourceKind::Spigot, entry.name.clone()),
        AddonSource::GitHub(_) => (SourceKind::GitHub, entry.name.clone()),
        _ => return None,
    })
}

fn project_of_result(found: &SearchResult) -> Option<(SourceKind, String)> {
    Some(match &found.next_step {
        NextStep::Add(addon) => match addon {
            AddonSource::Modrinth(modrinth) => (SourceKind::Modrinth, modrinth.id.clone()),
            AddonSource::CurseForge(found) => (SourceKind::CurseForge, found.project.clone()),
            AddonSource::Hangar(hangar) => (SourceKind::Hangar, hangar.project.clone()),
            AddonSource::Spigot(spigot) => (SourceKind::Spigot, spigot.resource.clone()),
            _ => return None,
        },
        NextStep::Open(GitHubListing::Releases { repository }) => {
            (SourceKind::GitHub, repository.to_string())
        }
        _ => return None,
    })
}

impl ProjectView {
    fn new(request: PageRequest, title: String) -> Self {
        Self {
            request,
            title,
            opened_from: None,
            found: None,
            wanted_version: None,
            page: None,
            tab: Tab::About,
            picks_a_version: false,
            focus: ProjectFocus::Button,
            scroll: 0,
            version: 0,
            link: 0,
            picture: 0,
            waiting_since: None,
            is_body_shown: false,
            is_asked_for: false,
            waits_to_be_opened: false,
            laid_out: None,
        }
    }

    pub(crate) fn take_in(
        &mut self,
        request: &PageRequest,
        page: &Result<Box<ProjectPage>, String>,
    ) {
        if self.request != *request || self.page.is_some() {
            return;
        }
        self.page = Some(page.clone());
        if self.loaded().is_some() && !self.tabs().contains(&self.tab) {
            self.tab = Tab::About;
        }
    }

    pub fn loaded(&self) -> Option<&ProjectPage> {
        self.page.as_ref()?.as_ref().ok().map(Box::as_ref)
    }

    pub(crate) fn count_in(&self, tab: Tab) -> usize {
        let Some(page) = self.loaded() else {
            return 0;
        };
        match tab {
            Tab::About => 0,
            Tab::Versions => page.releases.len(),
            Tab::Gallery => page.gallery.len(),
            Tab::Links => page.links.len(),
        }
    }

    pub(crate) fn tabs(&self) -> Vec<Tab> {
        let has_something = |tab: &Tab| *tab == Tab::About || self.count_in(*tab) > 0;

        match self.loaded() {
            Some(_) => TABS.into_iter().filter(has_something).collect(),
            None => Vec::new(),
        }
    }

    pub(crate) fn highlighted_mut(&mut self) -> Option<&mut usize> {
        match self.tab {
            Tab::Versions => Some(&mut self.version),
            Tab::Links => Some(&mut self.link),
            Tab::About | Tab::Gallery => None,
        }
    }

    pub(crate) fn release_to_download(&self) -> Option<&PageRelease> {
        let releases = &self.loaded()?.releases;
        let wanted = self.wanted_version.as_deref();
        let is_wanted = |release: &&PageRelease| {
            let release = &release.dated.release;

            wanted.is_some_and(|wanted| {
                wanted == release.version_number || wanted == release.version_id
            })
        };
        let is_release = |release: &&PageRelease| release.dated.channel == ListedChannel::Release;

        releases
            .iter()
            .find(is_wanted)
            .or_else(|| releases.iter().find(is_release))
            .or_else(|| releases.first())
    }
}

impl App {
    pub(crate) fn project(&self) -> Option<&ProjectView> {
        let is_beside = self.has_room_beside_the_results();
        match self.page()? {
            Page::Project(view) => Some(view),
            Page::Add(add) if is_beside => add.beside.shown.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn project_mut(&mut self) -> Option<&mut ProjectView> {
        let is_beside = self.has_room_beside_the_results();
        match self.page_mut()? {
            Page::Project(view) => Some(view),
            Page::Add(add) if is_beside => add.beside.shown.as_deref_mut(),
            _ => None,
        }
    }

    fn open_project(&mut self, mut view: ProjectView) {
        self.ui.ask_for_the_page(&mut view);
        self.open_page(Page::Project(Box::new(view)));
    }

    pub(crate) fn open_project_of_entry(&mut self, entry: &Entry) -> bool {
        let Some(view) = self.pack.view_of_entry(entry) else {
            return false;
        };
        self.open_project(view);

        true
    }

    pub(crate) fn open_versions_of_entry(&mut self, entry: &Entry) {
        if let Some(mut view) = self.pack.view_of_entry(entry) {
            view.tab = Tab::Versions;
            view.picks_a_version = true;
            view.focus = ProjectFocus::Body;
            self.open_project(view);
        }
    }

    pub(crate) fn view_of_result(&self, found: &SearchResult) -> Option<ProjectView> {
        let (source, project) = project_of_result(found)?;
        let header = self.header_here();
        let kind = self.kind_being_added();
        let loaders = kind.loaders(&header.loaders);
        let request = page_request(source, project, kind, loaders, &header);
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

    pub(crate) fn open_address(&mut self, address: ProjectAddress) {
        let header = self.header_here();
        let loaders = header.loaders.clone();
        let (source, project) = (address.source, address.project.clone());
        let kind = self.kind_being_added();
        let request = page_request(source, project, kind, loaders, &header);
        let mut view = ProjectView::new(request, address.project);
        view.wanted_version = address.version;
        self.open_project(view);
    }

    fn kind_being_added(&self) -> ProjectKind {
        self.add_page().map_or(ProjectKind::Mod, |add| add.kind)
    }

    pub(crate) fn project_arrived(
        &mut self,
        request: &PageRequest,
        page: &Result<Box<ProjectPage>, String>,
    ) {
        for waiting in &mut self.pages {
            waiting.behaviour_mut().take_in_project_page(request, page);
        }
    }
}

impl Ui {
    pub(crate) fn ask_for_the_page(&mut self, view: &mut ProjectView) {
        if !view.is_asked_for {
            view.is_asked_for = true;
            view.waits_to_be_opened = false;
            self.worker_requests
                .push(WorkerRequest::ProjectPage(view.request.clone()));
        }
    }
}

impl KnownPack {
    fn view_of_entry(&self, entry: &Entry) -> Option<ProjectView> {
        let (source, project) = project_of(entry)?;
        let loader = entry
            .modrinth()
            .and_then(|modrinth| modrinth.loader.clone());
        let header = self.header_of(Some(entry));
        let loaders = match loader {
            Some(loader) => vec![loader],
            None => ProjectKind::loaders_for_folder(&entry.folder, &header.loaders),
        };
        let kind = ProjectKind::in_folder(&entry.folder, &header.loaders);
        let request = page_request(source, project, kind, loaders, &header);
        let mut view = ProjectView::new(request, self.title(entry).clone());
        view.opened_from = Some(entry.id.clone());

        Some(view)
    }

    pub(crate) fn entry_shown(&self, view: &ProjectView) -> Option<Entry> {
        if let Some(entry) = view
            .opened_from
            .as_ref()
            .and_then(|id| Entry::find(&self.entries, id))
        {
            return Some(entry.clone());
        }
        let page = view.loaded()?;
        let names = [page.id.as_str(), page.slug.as_str()];

        self.entry_of(&self.entries, view.request.source, &names)
            .cloned()
    }

    fn is_project(&self, entry: &Entry, source: SourceKind, names: &[&str]) -> bool {
        let written = project_of(entry)
            .filter(|(own, _)| *own == source)
            .map(|(_, project)| project);
        let looked_up = self
            .info(entry)
            .filter(|_| source == SourceKind::Modrinth)
            .map(|info| info.project_id.clone());

        written.into_iter().chain(looked_up).any(|own| {
            names.iter().any(|name| match source {
                SourceKind::Modrinth => own == *name,
                _ => own.eq_ignore_ascii_case(name),
            })
        })
    }

    fn entry_of<'a>(
        &self,
        entries: &'a [Entry],
        source: SourceKind,
        names: &[&str],
    ) -> Option<&'a Entry> {
        Entry::walk(entries).find(|entry| self.is_project(entry, source, names))
    }

    pub(crate) fn version_held(&self, entry: &Entry) -> Option<String> {
        let locked = || self.info(entry)?.version_number.clone();

        entry.version.clone().or_else(locked)
    }
}

fn page_request(
    source: SourceKind,
    project: String,
    kind: ProjectKind,
    loaders: Vec<String>,
    header: &PackHeader,
) -> PageRequest {
    PageRequest {
        source,
        project,
        kind,
        loaders,
        minecraft: header.minecraft().map(str::to_owned),
    }
}

impl PageKeys for ProjectView {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, ui: &mut Ui) -> Option<Asked> {
        ui.notice = None;

        Some(Asked::in_app(move |app| {
            app.on_project_key(key.code);
        }))
    }

    fn footer_hints(&self, app: &App, hints: &mut Hints) {
        project_hints(app, self, hints);
        hints.back();
    }
}

impl PageBehaviour for ProjectView {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        self.movable_part()
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(project::draw)
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        let name = match self.opened_from {
            Some(_) => self.request.source.name().to_owned(),
            None => self
                .loaded()
                .map_or(&self.title, |page| &page.title)
                .clone(),
        };
        crumbs.push(crumb(None, name, Go::Depth(depth)));
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth > 0 && self.picks_a_version
    }

    fn panel_shows(&self) -> PanelShows {
        PanelShows::Versions
    }

    fn entry_it_is_about(&self) -> Option<&EntryId> {
        self.opened_from.as_ref()
    }

    fn take_in_project_page(
        &mut self,
        request: &PageRequest,
        page: &Result<Box<ProjectPage>, String>,
    ) {
        self.take_in(request, page);
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        self.opened_from
            .as_mut()
            .map_or(AfterReload::Stays, AfterReload::Follows)
    }

    fn close(self: Box<Self>) -> Option<Asked> {
        Some(Asked::in_app(move |app| {
            app.keep_the_closed_page(*self);
        }))
    }
}
