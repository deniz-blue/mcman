mod actions;
mod body;
mod keys;

use std::{rc::Rc, time::Instant};

use mcman_edit::{Entry, EntryId};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::{
    Candidate, Drill, Found, PageRequest, ProjectAddress, ProjectKind, ProjectPage, SourceKind,
    Then,
};
use url::Url;

use crate::{
    app::{App, Page},
    markdown::{Bases, Block},
    worker::Command,
};

pub(crate) use actions::OverviewRow;
pub(crate) use body::ROWS_KEPT_FOR_A_LATE_PICTURE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Overview,
    Versions,
    Gallery,
    Links,
}

#[derive(Clone)]
pub struct ProjectView {
    pub request: PageRequest,
    pub title: String,
    pub opened_from: Option<EntryId>,
    pub found: Option<Found>,
    pub wanted_version: Option<String>,
    pub page: Option<Result<Box<ProjectPage>, String>>,
    pub section: Section,
    pub scroll: u16,
    pub selected: usize,
    pub picture: usize,
    pub waiting_since: Option<Instant>,
    pub is_body_shown: bool,
    pub laid_out: Option<(u16, Rc<[Block]>)>,
}

pub(crate) fn bases_of(page: &ProjectPage) -> Bases {
    let address = |written: &Option<String>| Url::parse(written.as_deref()?).ok();

    Bases {
        links: address(&page.relative_links_from),
        pictures: address(&page.relative_pictures_from),
    }
}

pub(crate) fn project_of(entry: &Entry) -> Option<(SourceKind, String)> {
    if let Some(modrinth) = &entry.modrinth {
        return Some((SourceKind::Modrinth, modrinth.project.clone()));
    }
    let source = match entry.addon_kind()? {
        AddonKind::CurseForge => SourceKind::CurseForge,
        AddonKind::Hangar => SourceKind::Hangar,
        AddonKind::GitHub => SourceKind::GitHub,
        _ => return None,
    };
    let numbered = entry
        .details
        .iter()
        .find(|(label, _)| *label == "curseforge");
    let name = numbered.map_or(&entry.name, |(_, id)| id);

    Some((source, name.clone()))
}

fn project_of_result(found: &Found) -> Option<(SourceKind, String)> {
    Some(match &found.then {
        Then::Add(Candidate::Modrinth { project, .. }) => (SourceKind::Modrinth, project.clone()),
        Then::Add(Candidate::CurseForge { project_id, .. }) => {
            (SourceKind::CurseForge, project_id.to_string())
        }
        Then::Add(Candidate::Hangar { project, .. }) => (SourceKind::Hangar, project.clone()),
        Then::Open(Drill::Releases { repository }) => (SourceKind::GitHub, repository.clone()),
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
            section: Section::Overview,
            scroll: 0,
            selected: 0,
            picture: 0,
            waiting_since: None,
            is_body_shown: false,
            laid_out: None,
        }
    }

    pub fn loaded(&self) -> Option<&ProjectPage> {
        self.page.as_ref()?.as_ref().ok().map(Box::as_ref)
    }
}

impl App {
    pub(crate) fn project(&self) -> Option<&ProjectView> {
        match self.page() {
            Page::Project(view) => Some(view),
            _ => None,
        }
    }

    pub(crate) fn project_mut(&mut self) -> Option<&mut ProjectView> {
        match self.page_mut()? {
            Page::Project(view) => Some(view),
            _ => None,
        }
    }

    fn open_project(&mut self, view: ProjectView) {
        self.commands
            .push(Command::ProjectPage(view.request.clone()));
        self.open_page(Page::Project(Box::new(view)));
    }

    fn request_for(
        &self,
        source: SourceKind,
        project: String,
        loaders: Vec<String>,
    ) -> PageRequest {
        PageRequest {
            source,
            project,
            loaders,
            minecraft: self.header.minecraft.clone(),
        }
    }

    fn view_of_entry(&self, entry: &Entry) -> Option<ProjectView> {
        let (source, project) = project_of(entry)?;
        let loader = entry
            .modrinth
            .as_ref()
            .and_then(|modrinth| modrinth.loader.clone());
        let loaders = match loader {
            Some(loader) => vec![loader],
            None => self.kind_of(entry).loaders(&self.header.loaders),
        };
        let request = self.request_for(source, project, loaders);
        let mut view = ProjectView::new(request, self.title(entry).to_owned());
        view.opened_from = Some(entry.id.clone());

        Some(view)
    }

    pub(crate) fn open_project_of_entry(&mut self, entry: &Entry) -> bool {
        let Some(view) = self.view_of_entry(entry) else {
            return false;
        };
        self.open_project(view);

        true
    }

    pub(crate) fn open_versions_of_entry(&mut self, entry: &Entry) {
        if let Some(mut view) = self.view_of_entry(entry) {
            view.section = Section::Versions;
            self.open_project(view);
        }
    }

    pub(crate) fn open_project_of_result(&mut self, found: &Found) -> bool {
        let Some((source, project)) = project_of_result(found) else {
            return false;
        };
        let loaders = self.kind_being_added().loaders(&self.header.loaders);
        let request = self.request_for(source, project, loaders);
        let mut view = ProjectView::new(request, found.title.clone());
        view.found = Some(found.clone());
        self.open_project(view);

        true
    }

    pub(crate) fn open_address(&mut self, address: ProjectAddress) {
        let loaders = self.header.loaders.clone();
        let request = self.request_for(address.source, address.project.clone(), loaders);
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
        page: Result<Box<ProjectPage>, String>,
    ) {
        for waiting in &mut self.pages {
            if let Page::Project(view) = waiting {
                if view.request == *request && view.page.is_none() {
                    view.page = Some(page.clone());
                }
            }
        }
    }

    pub(crate) fn entry_shown(&self, view: &ProjectView) -> Option<Entry> {
        if let Some(entry) = view
            .opened_from
            .as_ref()
            .and_then(|id| Entry::find(&self.entries, id))
        {
            return Some(entry);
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
        entries
            .iter()
            .find_map(|entry| match self.is_project(entry, source, names) {
                true => Some(entry),
                false => self.entry_of(&entry.children, source, names),
            })
    }

    pub(crate) fn version_held(&self, entry: &Entry) -> Option<String> {
        let locked = || self.info(entry)?.version_number.clone();

        entry.version.clone().or_else(locked)
    }

    pub(crate) fn sections(&self, view: &ProjectView) -> Vec<(Section, usize)> {
        let Some(page) = view.loaded() else {
            return Vec::new();
        };
        let counted = [
            (Section::Versions, page.releases.len()),
            (Section::Gallery, page.gallery.len()),
            (Section::Links, page.links.len()),
        ];

        counted
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    pub(crate) fn open_section(&mut self, section: Section) {
        if let Some(view) = self.project() {
            let view = ProjectView {
                section,
                scroll: 0,
                selected: 0,
                ..view.clone()
            };
            self.open_page(Page::Project(Box::new(view)));
        }
    }

    pub(crate) fn rows_in_section(&self, view: &ProjectView) -> usize {
        let Some(page) = view.loaded() else {
            return 0;
        };
        match view.section {
            Section::Overview => self.overview_rows(view).len(),
            Section::Versions => page.releases.len(),
            Section::Links => page.links.len(),
            Section::Gallery => 0,
        }
    }
}
