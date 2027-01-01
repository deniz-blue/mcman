use mcman_edit::EntryId;
use mcman_editing::find::SearchResult;
use mcman_types::Side;
use tokio::sync::oneshot;

use crate::app::{pack::KnownPack, ui::Ui, App, CommandPalette, EntryPage, PlayPage, ProjectView};

mod add;
mod add_menu;
mod behaviour;
mod choose;
mod confirm;
mod destination;
mod details;
mod diff;
mod findings;
mod help;
mod keys;
mod naming;
mod pick;
mod preview;
mod requests;
mod save_as;
mod setting_choice;
mod settings;

pub(crate) use add::draw::SearchView;
pub(crate) use add::AddChoices;
pub use add::{AddFocus, AddPage};
pub use add_menu::AddMenu;
pub(crate) use add_menu::MenuChoice;
pub(crate) use behaviour::{
    AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PanelShows, Popup,
};
pub use choose::ChoosePage;
pub use confirm::ConfirmPage;
pub use destination::DestinationPage;
pub(crate) use destination::FolderFor;
pub use details::DetailsPage;
pub use diff::DiffPage;
pub use findings::FindingsPage;
pub use help::HelpPage;
pub(crate) use naming::NameToType;
pub use naming::{Folder, Naming};
pub use pick::PickPage;
pub use preview::PreviewPage;
pub(crate) use requests::PageRequest;
pub use save_as::SaveAsPage;
pub use setting_choice::SettingChoicePage;
pub use settings::SettingsPage;

pub enum Page {
    Details(Box<DetailsPage>),
    Entry(Box<EntryPage>),
    AddMenu(Box<AddMenu>),
    Naming(Box<Naming>),
    Play(Box<PlayPage>),
    Pick(Box<PickPage>),
    Project(Box<ProjectView>),
    Preview(Box<PreviewPage>),
    Add(Box<AddPage>),
    Choose(Box<ChoosePage>),
    Confirm(Box<ConfirmPage>),
    Destination(Box<DestinationPage>),
    Diff(Box<DiffPage>),
    Help(Box<HelpPage>),
    Settings(Box<SettingsPage>),
    SettingChoice(Box<SettingChoicePage>),
    CommandPalette(Box<CommandPalette>),
    Findings(Box<FindingsPage>),
    SaveAs(Box<SaveAsPage>),
}

macro_rules! in_its_box {
    ($page:expr, $inner:ident => $hand_out:expr) => {
        match $page {
            Page::Details($inner) => $hand_out,
            Page::Entry($inner) => $hand_out,
            Page::AddMenu($inner) => $hand_out,
            Page::Naming($inner) => $hand_out,
            Page::Play($inner) => $hand_out,
            Page::Pick($inner) => $hand_out,
            Page::Project($inner) => $hand_out,
            Page::Preview($inner) => $hand_out,
            Page::Add($inner) => $hand_out,
            Page::Choose($inner) => $hand_out,
            Page::Confirm($inner) => $hand_out,
            Page::Destination($inner) => $hand_out,
            Page::Diff($inner) => $hand_out,
            Page::Help($inner) => $hand_out,
            Page::Settings($inner) => $hand_out,
            Page::SettingChoice($inner) => $hand_out,
            Page::CommandPalette($inner) => $hand_out,
            Page::Findings($inner) => $hand_out,
            Page::SaveAs($inner) => $hand_out,
        }
    };
}

impl Page {
    pub(crate) fn behaviour(&self) -> &dyn PageBehaviour {
        in_its_box!(self, page => &**page)
    }

    pub(crate) fn behaviour_mut(&mut self) -> &mut dyn PageBehaviour {
        in_its_box!(self, page => &mut **page)
    }

    pub(crate) fn results_mut(&mut self) -> Option<&mut Results> {
        match self {
            Self::Add(add) => Some(&mut add.results),
            Self::Choose(choose) => Some(&mut choose.results),
            _ => None,
        }
    }

    fn into_behaviour(self) -> Box<dyn PageBehaviour> {
        in_its_box!(self, page => page)
    }
}

pub(crate) struct ShownPage<'a> {
    pub page: &'a mut dyn PageBehaviour,
    pub pack: &'a KnownPack,
    pub ui: &'a mut Ui,
}

#[derive(Default)]
pub struct Results {
    pub found: Vec<SearchResult>,
    pub selected: usize,
    pub(crate) awaited: Option<oneshot::Receiver<Result<Vec<SearchResult>, String>>>,
    pub searching: bool,
    pub problem: Option<String>,
}

impl Results {
    pub fn current(&self) -> Option<&SearchResult> {
        self.found.get(self.selected)
    }

    pub(crate) fn receive(&mut self) -> bool {
        let Some(Ok(found)) = self.awaited.as_mut().map(oneshot::Receiver::try_recv) else {
            return false;
        };
        self.awaited = None;
        self.searching = false;
        self.selected = 0;
        match found {
            Ok(found) => {
                self.found = found;
                self.problem = None;
            }
            Err(error) => {
                self.found.clear();
                self.problem = Some(error);
            }
        }

        true
    }
}

#[derive(Clone, Copy)]
pub struct SideSetting(pub Option<Side>);

pub(crate) enum SideOf {
    Entries(Vec<EntryId>),
    Addition,
}

impl App {
    pub fn page(&self) -> Option<&Page> {
        self.pages.last()
    }

    pub(crate) fn page_mut(&mut self) -> Option<&mut Page> {
        self.pages.last_mut()
    }

    pub(crate) fn shown_page(&self) -> &dyn PageBehaviour {
        match self.pages.last() {
            Some(page) => page.behaviour(),
            None => &self.tree,
        }
    }

    pub(crate) fn shown_page_mut(&mut self) -> ShownPage<'_> {
        let page: &mut dyn PageBehaviour = match self.pages.last_mut() {
            Some(page) => page.behaviour_mut(),
            None => &mut self.tree,
        };

        ShownPage {
            page,
            pack: &self.pack,
            ui: &mut self.ui,
        }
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
        if let Some(request) = closed.into_behaviour().close() {
            self.carry_out(request);
        }
    }

    pub(crate) fn is_on_tree(&self) -> bool {
        self.pages.is_empty()
    }

    pub(crate) fn add_page(&self) -> Option<&AddPage> {
        AddPage::among(&self.pages)
    }

    pub(crate) fn add_page_mut(&mut self) -> Option<&mut AddPage> {
        AddPage::among_mut(&mut self.pages)
    }

    pub(crate) fn results_mut(&mut self) -> Option<&mut Results> {
        self.pages.last_mut()?.results_mut()
    }
}
