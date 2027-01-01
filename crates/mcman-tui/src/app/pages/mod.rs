use std::time::Instant;

use mcman_editing::{find::SearchResult, save::SavePlan, source_kind::SourceKind};
use mcman_model::project_kind::ProjectKind;
use mcman_types::Side;
use tui_input::Input;

use crate::app::{
    mouse::WHEEL_ROWS, AddMenu, App, EntryPage, Naming, PagesBeside, Palette, PickPage, PlayPage,
    PlayView, ProjectView, SaveAsPage,
};
use mcman_edit::EntryId;

mod confirm;
mod destination;
mod details;
mod findings;
mod help;
mod keys;
mod preview;
mod requests;
mod setting_choice;
mod settings;

pub use confirm::ConfirmPage;
pub(crate) use confirm::Placement;
pub use destination::DestinationPage;
pub use details::DetailsPage;
pub use findings::FindingsPage;
pub use help::HelpPage;
pub use preview::PreviewPage;
pub use setting_choice::SettingChoicePage;
pub use settings::SettingsPage;

pub enum Page {
    Tree,
    Details(DetailsPage),
    Entry(EntryPage),
    AddMenu(AddMenu),
    Naming(Box<Naming>),
    Play(Box<PlayPage>),
    Pick(Box<PickPage>),
    Project(Box<ProjectView>),
    Preview(PreviewPage),
    Add(Box<AddPage>),
    Choose(Box<ChoosePage>),
    Confirm(Box<ConfirmPage>),
    Destination(DestinationPage),
    Diff { plan: SavePlan, scroll: u16 },
    Help(HelpPage),
    Settings(SettingsPage),
    SettingChoice(SettingChoicePage),
    Commands(Palette),
    Findings(FindingsPage),
    SaveAs(Box<SaveAsPage>),
}

impl Page {
    pub(crate) fn rows_per_notch(&self) -> isize {
        match self {
            Self::AddMenu(_)
            | Self::Play(_)
            | Self::Pick(_)
            | Self::Choose(_)
            | Self::Confirm(_)
            | Self::Destination(_)
            | Self::Settings(_)
            | Self::SettingChoice(_)
            | Self::Commands(_) => 1,
            Self::Tree
            | Self::Details(_)
            | Self::Entry(_)
            | Self::Naming(_)
            | Self::Project(_)
            | Self::Preview(_)
            | Self::Add(_)
            | Self::Diff { .. }
            | Self::Help(_)
            | Self::Findings(_)
            | Self::SaveAs(_) => WHEEL_ROWS,
        }
    }

    pub(crate) fn takes_text(&self) -> bool {
        match self {
            Self::Add(_) | Self::Commands(_) | Self::Naming(_) | Self::SaveAs(_) => true,
            Self::Entry(page) => page.typing.is_some(),
            Self::Pick(pick) => pick.typed.is_some(),
            Self::Play(page) => matches!(page.view, PlayView::Choosing(_)),
            Self::Tree
            | Self::Details(_)
            | Self::AddMenu(_)
            | Self::Project(_)
            | Self::Preview(_)
            | Self::Choose(_)
            | Self::Confirm(_)
            | Self::Destination(_)
            | Self::Diff { .. }
            | Self::Help(_)
            | Self::Settings(_)
            | Self::SettingChoice(_)
            | Self::Findings(_) => false,
        }
    }

    pub(crate) fn rows_of_a_jump(&self, rows_on_screen: usize) -> usize {
        match self {
            Self::Add(_) | Self::Choose(_) => rows_on_screen / 2,
            Self::Tree
            | Self::Details(_)
            | Self::Entry(_)
            | Self::AddMenu(_)
            | Self::Naming(_)
            | Self::Play(_)
            | Self::Pick(_)
            | Self::Project(_)
            | Self::Preview(_)
            | Self::Confirm(_)
            | Self::Destination(_)
            | Self::Diff { .. }
            | Self::Help(_)
            | Self::Settings(_)
            | Self::SettingChoice(_)
            | Self::Commands(_)
            | Self::Findings(_)
            | Self::SaveAs(_) => rows_on_screen,
        }
    }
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
    pub(crate) fn among(pages: &[Page]) -> Option<&Self> {
        pages.iter().rev().find_map(|page| match page {
            Page::Add(add) => Some(add.as_ref()),
            _ => None,
        })
    }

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
        self.ui.notice = None;
        self.ui.value_menu = None;
        self.pages.push(page);
    }

    pub(crate) fn back(&mut self) {
        self.ui.notice = None;
        self.ui.value_menu = None;
        if self.pack.is_browsing() && self.pages.len() <= 1 {
            return self.ui.quit();
        }
        if let Some(closed) = self.pages.pop() {
            self.page_closed(closed);
        }
    }

    pub(crate) fn back_to(&mut self, depth: usize) {
        self.ui.notice = None;
        self.ui.value_menu = None;
        let closed = self.pages.split_off(depth.min(self.pages.len()));
        for page in closed.into_iter().rev() {
            self.page_closed(page);
        }
    }

    fn page_closed(&mut self, closed: Page) {
        match closed {
            Page::Diff { .. } => self.ui.after_saving = None,
            Page::Project(view) => self.keep_the_closed_page(*view),
            Page::Naming(naming) => self.take_back_if_unnamed(*naming),
            Page::Tree
            | Page::Details(_)
            | Page::Entry(_)
            | Page::AddMenu(_)
            | Page::Play(_)
            | Page::Pick(_)
            | Page::Preview(_)
            | Page::Add(_)
            | Page::Choose(_)
            | Page::Confirm(_)
            | Page::Destination(_)
            | Page::Help(_)
            | Page::Settings(_)
            | Page::SettingChoice(_)
            | Page::Commands(_)
            | Page::Findings(_)
            | Page::SaveAs(_) => {}
        }
    }

    pub(crate) fn is_on_tree(&self) -> bool {
        self.pages.is_empty()
    }

    pub(crate) fn add_page(&self) -> Option<&AddPage> {
        AddPage::among(&self.pages)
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
