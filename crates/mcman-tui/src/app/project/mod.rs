mod actions;
mod behaviour;
mod body;
mod keys;
mod opening;

use std::{rc::Rc, time::Instant};

use mcman_edit::{Entry, EntryId};
use mcman_editing::{
    find::SearchResult,
    project_page::{PageRequest, ProjectPage, KINDS_WITH_A_PROJECT_PAGE},
    providers::{ListedChannel, PublishedRelease},
};
use mcman_model::addons::{AddonKind, AddonSource};

use crate::{
    app::{pack::KnownPack, App, Page},
    markdown::MarkdownBlock,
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
    pub laid_out: Option<LaidOutBody>,
}

pub struct LaidOutBody {
    pub for_width: u16,
    pub blocks: Rc<[MarkdownBlock]>,
}

fn has_a_page(addon: &AddonSource) -> bool {
    KINDS_WITH_A_PROJECT_PAGE.contains(&addon.kind())
}

pub(crate) fn project_of(entry: &Entry) -> Option<&AddonSource> {
    entry.addon().filter(|addon| has_a_page(addon))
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
            Tab::Gallery => page.project.gallery.len(),
            Tab::Links => page.project.links.len(),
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

    pub(crate) fn release_to_download(&self) -> Option<&PublishedRelease> {
        let releases = &self.loaded()?.releases;
        let wanted = self.wanted_version.as_deref();
        let is_wanted = |release: &&PublishedRelease| {
            wanted.is_some_and(|wanted| release.file.is_written_as(wanted))
        };
        let is_release =
            |release: &&PublishedRelease| release.channel == Some(ListedChannel::Release);

        releases
            .iter()
            .find(is_wanted)
            .or_else(|| releases.iter().find(is_release))
            .or_else(|| releases.first())
    }
}

impl ProjectView {
    pub(crate) fn entry_shown(&self, pack: &KnownPack) -> Option<Entry> {
        if let Some(entry) = self
            .opened_from
            .as_ref()
            .and_then(|id| Entry::find(&pack.entries, id))
        {
            return Some(entry.clone());
        }
        let page = self.loaded()?;
        let names = [page.project.id.as_str(), page.project.slug.as_str()];

        Entry::walk(&pack.entries)
            .find(|entry| self.is_of(pack, entry, &names))
            .cloned()
    }

    fn is_of(&self, pack: &KnownPack, entry: &Entry, names: &[&str]) -> bool {
        let source = self.request.source.kind();
        let written = project_of(entry)
            .filter(|own| own.kind() == source)
            .map(AddonSource::name);
        let looked_up = pack
            .versions_of(entry)
            .filter(|_| source == AddonKind::Modrinth)
            .map(|found| found.project.id.to_string());

        written.into_iter().chain(looked_up).any(|own| {
            names.iter().any(|name| match source {
                AddonKind::Modrinth => own == *name,
                _ => own.eq_ignore_ascii_case(name),
            })
        })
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
