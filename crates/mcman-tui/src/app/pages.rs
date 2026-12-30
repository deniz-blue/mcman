use std::{path::PathBuf, time::Instant};

use mcman_check::summary::CheckSummary;
use mcman_edit::EntryId;
use mcman_editing::{
    additions::PlannedAddons, candidate::Candidate, disk::FilePreview, find::SearchResult,
    save::SavePlan, source_kind::SourceKind,
};
use mcman_model::project_kind::ProjectKind;
use mcman_types::Side;
use tui_input::Input;

use crate::{
    app::{
        AddMenu, App, EntryPage, Naming, PagesBeside, Palette, PickPage, PlayPage, ProjectView,
        SaveAsPage,
    },
    settings::Setting,
};

pub enum Page {
    Tree,
    Details(Details),
    Entry(EntryPage),
    AddMenu(AddMenu),
    Naming(Box<Naming>),
    Play(Box<PlayPage>),
    Pick(Box<PickPage>),
    Project(Box<ProjectView>),
    Preview(Preview),
    Add(Box<AddPage>),
    Choose(Box<ChoosePage>),
    Confirm(Box<ConfirmPage>),
    Destination {
        selected: usize,
        moving: Option<EntryId>,
    },
    Diff {
        plan: SavePlan,
        scroll: usize,
    },
    Help {
        scroll: u16,
    },
    Settings {
        selected: usize,
    },
    Choice {
        setting: Setting,
        selected: usize,
    },
    Commands(Palette),
    Findings {
        summary: CheckSummary,
        scroll: u16,
    },
    SaveAs(Box<SaveAsPage>),
}

pub struct Details {
    pub id: EntryId,
    pub scroll: u16,
}

pub struct Preview {
    pub id: EntryId,
    pub path: PathBuf,
    pub content: Option<Result<FilePreview, String>>,
    pub scroll: u16,
}

#[derive(Default)]
pub struct Results {
    pub found: Vec<SearchResult>,
    pub selected: usize,
    pub generation: u64,
    pub searching: bool,
    pub problem: Option<String>,
}

impl Results {
    pub fn current(&self) -> Option<&SearchResult> {
        self.found.get(self.selected)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddFocus {
    Types,
    Input,
    Results,
}

pub struct AddPage {
    pub input: Input,
    pub sources: Vec<SourceKind>,
    pub source: usize,
    pub kind: ProjectKind,
    pub destination: Option<Vec<String>>,
    pub results: Results,
    pub due: Option<Instant>,
    pub opens_the_only_result: bool,
    pub focus: AddFocus,
    pub(crate) beside: PagesBeside,
}

impl AddPage {
    pub fn source(&self) -> SourceKind {
        self.sources[self.source]
    }

    pub(crate) fn offer(&mut self, sources: Vec<SourceKind>) {
        let chosen = self.source();
        self.sources = sources;
        self.source = self
            .sources
            .iter()
            .position(|source| *source == chosen)
            .unwrap_or_default();
    }

    pub fn focused(&self) -> AddFocus {
        match self.focus {
            AddFocus::Results if self.results.found.is_empty() => AddFocus::Input,
            focus => focus,
        }
    }
}

pub struct ChoosePage {
    pub title: String,
    pub results: Results,
}

#[derive(Clone, Copy)]
pub struct SideSetting(pub Option<Side>);

pub struct ConfirmPage {
    pub found: SearchResult,
    pub candidate: Candidate,
    pub plan: Option<Result<PlannedAddons, String>>,
    pub generation: u64,
    pub side: Option<SideSetting>,
    pub selected: usize,
    pub adds_when_planned: bool,
}

pub(crate) enum SideOf {
    Entries(Vec<EntryId>),
    Addition,
}

impl App {
    pub fn page(&self) -> &Page {
        self.pages.last().unwrap_or(&Page::Tree)
    }

    pub(crate) fn page_mut(&mut self) -> Option<&mut Page> {
        self.pages.last_mut()
    }

    pub(crate) fn open_page(&mut self, page: Page) {
        self.notice = None;
        self.value_menu = None;
        self.pages.push(page);
    }

    pub(crate) fn back(&mut self) {
        self.notice = None;
        self.value_menu = None;
        if self.is_browsing() && self.pages.len() <= 1 {
            return self.quit();
        }
        if let Some(closed) = self.pages.pop() {
            self.page_closed(closed);
        }
    }

    pub(crate) fn back_to(&mut self, depth: usize) {
        self.notice = None;
        self.value_menu = None;
        let closed = self.pages.split_off(depth.min(self.pages.len()));
        for page in closed.into_iter().rev() {
            self.page_closed(page);
        }
    }

    fn page_closed(&mut self, closed: Page) {
        match closed {
            Page::Diff { .. } => self.after_saving = None,
            Page::Project(view) => self.keep_the_closed_page(*view),
            closed => self.take_back_if_unnamed(closed),
        }
    }

    pub(crate) fn is_on_tree(&self) -> bool {
        self.pages.is_empty()
    }

    pub(crate) fn add_page(&self) -> Option<&AddPage> {
        self.pages.iter().rev().find_map(|page| match page {
            Page::Add(add) => Some(add.as_ref()),
            _ => None,
        })
    }

    pub(crate) fn add_page_mut(&mut self) -> Option<&mut AddPage> {
        self.pages.iter_mut().rev().find_map(|page| match page {
            Page::Add(add) => Some(add.as_mut()),
            _ => None,
        })
    }

    pub(crate) fn results_mut(&mut self) -> Option<&mut Results> {
        match self.pages.last_mut()? {
            Page::Add(add) => Some(&mut add.results),
            Page::Choose(choose) => Some(&mut choose.results),
            _ => None,
        }
    }
}
