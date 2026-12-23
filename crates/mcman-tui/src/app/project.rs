use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use mcman_edit::{Edit, Entry, EntryId, Release};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::{
    Candidate, Dependency, Drill, Found, PageRelease, PageRequest, ProjectKind, ProjectPage,
    SourceKind, Then,
};
use ratatui::crossterm::event::KeyCode;
use url::Url;

use crate::{
    app::{
        keys::{moved, scrolled},
        App, Page,
    },
    markdown::{self, Bases, Block},
    pictures::{Fill, PictureKey},
    view::columns_of_the_body,
    worker::Command,
};

const LONGEST_WAIT_FOR_PICTURES: Duration = Duration::from_millis(1500);
pub(crate) const PICTURE_ROWS: u16 = 20;
pub(crate) const ROWS_KEPT_FOR_A_LATE_PICTURE: u16 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    About,
    Gallery,
    Versions,
    Needs,
}

pub struct ProjectView {
    pub request: PageRequest,
    pub title: String,
    pub opened_from: Option<EntryId>,
    pub found: Option<Found>,
    pub page: Option<Result<Box<ProjectPage>, String>>,
    pub tab: Tab,
    pub scroll: u16,
    pub selected: usize,
    pub picture: usize,
    pub is_enlarged: bool,
    pub waiting_since: Option<Instant>,
    pub is_body_shown: bool,
    pub laid_out: Option<(u16, Rc<[Block]>)>,
}

pub enum Needed {
    Dependency(Dependency),
    NeededBy(EntryId, String),
}

pub(crate) fn bases_of(page: &ProjectPage) -> Bases {
    let address = |written: &Option<String>| Url::parse(written.as_deref()?).ok();

    Bases {
        links: address(&page.relative_links_from),
        pictures: address(&page.relative_pictures_from),
    }
}

fn project_of(entry: &Entry) -> Option<(SourceKind, String)> {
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
            page: None,
            tab: Tab::About,
            scroll: 0,
            selected: 0,
            picture: 0,
            is_enlarged: false,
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

    pub(crate) fn open_project_of_entry(&mut self, entry: &Entry) -> bool {
        let Some((source, project)) = project_of(entry) else {
            return false;
        };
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
        self.open_project(view);

        true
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

    pub(crate) fn number_held(&self, view: &ProjectView, entry: &Entry) -> String {
        let held = self.version_held(entry).unwrap_or_default();
        let releases = view.loaded().map(|page| page.releases.iter());
        let named = releases
            .into_iter()
            .flatten()
            .map(|release| &release.dated.release)
            .find(|release| release.version_id == held);

        named.map_or(held, |release| release.version_number.clone())
    }

    pub(crate) fn release_shown<'a>(&self, view: &'a ProjectView) -> Option<&'a PageRelease> {
        let releases = &view.loaded()?.releases;
        let held = self
            .entry_shown(view)
            .and_then(|entry| self.version_held(&entry));
        let is_held = |release: &&PageRelease| {
            let release = &release.dated.release;
            held.as_deref()
                .is_some_and(|held| held == release.version_number || held == release.version_id)
        };

        releases.iter().find(is_held).or_else(|| releases.first())
    }

    pub(crate) fn needed(&self, view: &ProjectView) -> Vec<Needed> {
        let dependencies = self
            .release_shown(view)
            .into_iter()
            .flat_map(|release| release.dependencies.iter().cloned())
            .map(Needed::Dependency);
        let needing = self
            .entry_shown(view)
            .map(|entry| self.entries_needing(&entry))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name)| Needed::NeededBy(id, name));

        dependencies.chain(needing).collect()
    }

    pub(crate) fn has_project_of(&self, source: SourceKind, project: &str) -> bool {
        self.entry_of(&self.entries, source, &[project]).is_some()
    }

    pub(crate) fn tabs(&self, view: &ProjectView) -> Vec<Tab> {
        let Some(page) = view.loaded() else {
            return vec![Tab::About];
        };
        let mut tabs = vec![Tab::About];
        if !page.gallery.is_empty() {
            tabs.push(Tab::Gallery);
        }
        if !page.releases.is_empty() {
            tabs.push(Tab::Versions);
        }
        if !self.needed(view).is_empty() {
            tabs.push(Tab::Needs);
        }

        tabs
    }

    pub(crate) fn show_tab(&mut self, tab: Tab) {
        if let Some(view) = self.project_mut() {
            view.tab = tab;
            view.scroll = 0;
            view.selected = 0;
            view.is_enlarged = false;
        }
    }

    fn switch_tab(&mut self, by: isize) {
        let Some(view) = self.project() else {
            return;
        };
        let tabs = self.tabs(view);
        let at = tabs.iter().position(|tab| *tab == view.tab).unwrap_or(0);
        let next = (at as isize + by).rem_euclid(tabs.len() as isize);
        self.show_tab(tabs[next as usize]);
    }

    fn rows_in_tab(&self, view: &ProjectView) -> usize {
        match view.tab {
            Tab::Versions => view.loaded().map_or(0, |page| page.releases.len()),
            Tab::Needs => self.needed(view).len(),
            Tab::About | Tab::Gallery => 0,
        }
    }

    fn turn_gallery(&mut self, by: isize) {
        let Some(view) = self.project_mut() else {
            return;
        };
        let count = view.loaded().map_or(0, |page| page.gallery.len());
        if count > 0 {
            view.picture = (view.picture as isize + by).rem_euclid(count as isize) as usize;
        }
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

    fn add_project(&mut self, picked: Option<Release>) {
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

    fn update_project(&mut self) {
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

    fn remove_project(&mut self) {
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
        let Some(release) = view
            .loaded()
            .and_then(|page| page.releases.get(view.selected))
            .map(|release| release.dated.release.clone())
        else {
            return;
        };
        match self.entry_shown(view) {
            Some(entry) if entry.actions.update => {
                self.edit(Edit::SetVersion {
                    id: entry.id,
                    release,
                });
            }
            Some(entry) if entry.actions.pin => {
                self.edit(Edit::Pin {
                    id: entry.id,
                    release,
                });
            }
            Some(_) => {}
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

    fn act_on_tab(&mut self) {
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

    pub(crate) fn on_project_key(&mut self, code: KeyCode) {
        let page_rows = self.page_rows;
        let Some(view) = self.project() else {
            return;
        };
        let (tab, is_enlarged, rows) = (view.tab, view.is_enlarged, self.rows_in_tab(view));

        match code {
            KeyCode::Esc | KeyCode::Backspace if is_enlarged => self.act_on_tab(),
            KeyCode::Esc | KeyCode::Backspace => self.back(),
            KeyCode::Tab => self.switch_tab(1),
            KeyCode::BackTab => self.switch_tab(-1),
            KeyCode::Left | KeyCode::Char('h') if tab == Tab::Gallery => self.turn_gallery(-1),
            KeyCode::Right | KeyCode::Char('l') if tab == Tab::Gallery => self.turn_gallery(1),
            KeyCode::Left | KeyCode::Char('h') => self.switch_tab(-1),
            KeyCode::Right | KeyCode::Char('l') => self.switch_tab(1),
            KeyCode::Enter => self.act_on_tab(),
            KeyCode::Char('a') => self.add_project(None),
            KeyCode::Char('u') => self.update_project(),
            KeyCode::Char('d') | KeyCode::Delete => self.remove_project(),
            KeyCode::Char('o') => {
                let page = self.project().and_then(ProjectView::loaded);
                if let Some(link) = page.and_then(|page| page.links.first()) {
                    let url = link.url.clone();
                    self.open_link(url);
                }
            }
            code => {
                let Some(view) = self.project_mut() else {
                    return;
                };
                match view.tab {
                    Tab::Versions | Tab::Needs => {
                        view.selected = moved(view.selected, code, rows, page_rows);
                    }
                    Tab::About => {
                        view.scroll = scrolled(view.scroll, code, page_rows);
                    }
                    Tab::Gallery => {}
                }
            }
        }
    }

    pub(crate) fn body_picture_key(&self, url: &str, width: Option<u32>) -> PictureKey {
        let column = columns_of_the_body(self.frame_columns);
        let columns = width.map_or(column, |width| {
            let cell = u32::from(self.pictures.cell().0);

            u16::try_from(width.div_ceil(cell))
                .unwrap_or(column)
                .min(column)
        });
        let rows = match self.pictures.was_shown_empty(url) {
            true => ROWS_KEPT_FOR_A_LATE_PICTURE,
            false => PICTURE_ROWS,
        };

        PictureKey {
            url: url.to_owned(),
            columns: columns.max(1),
            rows,
            fill: Fill::Shrink,
        }
    }

    pub(crate) fn show_body_when_ready(&mut self, now: Instant) {
        let Some(view) = self.project() else {
            return;
        };
        let Some(page) = view.loaded().filter(|_| !view.is_body_shown) else {
            return;
        };
        let wanted: Vec<PictureKey> = match self.pictures.are_shown() {
            true => markdown::pictures_in(&page.body, &bases_of(page))
                .into_iter()
                .map(|picture| self.body_picture_key(&picture.url, picture.width))
                .collect(),
            false => Vec::new(),
        };
        let since = view.waiting_since.unwrap_or(now);
        for key in &wanted {
            self.pictures.want(key);
        }
        let is_ready = wanted.iter().all(|key| self.pictures.is_settled(key))
            || now.duration_since(since) >= LONGEST_WAIT_FOR_PICTURES;

        if let Some(view) = self.project_mut() {
            view.waiting_since = Some(since);
            view.is_body_shown = is_ready;
        }
    }
}
