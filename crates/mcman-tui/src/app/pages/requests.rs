use kdl::KdlValue;
use mcman_edit::EntryId;
use mcman_editing::additions::PlannedAddons;
use mcman_model::addons::AddonSource;
use ratatui::crossterm::event::KeyEvent;

use super::{AddChoices, Page, SideOf, SideSetting};
use crate::{app::App, settings::Setting};

pub(crate) enum PageRequest {
    Nothing,
    Back,
    Open(Page),
    ApplySetting {
        setting: Setting,
        choice: usize,
    },
    DestinationPicked {
        moving: Option<EntryId>,
        folder: Option<EntryId>,
    },
    Add {
        planned: PlannedAddons,
        side: Option<SideSetting>,
        addon: AddonSource,
        add_choices: AddChoices,
    },
    ChooseDestination,
    OpenResult {
        is_without_asking: bool,
    },
    SubmitSearch {
        is_without_asking: bool,
    },
    SearchAsTyped,
    Picked {
        entry: EntryId,
        field: String,
        value: Option<String>,
    },
    ChooseSideOfTheAddition(Option<SideSetting>),
    InApp(Box<dyn FnOnce(&mut App)>),
}

impl PageRequest {
    pub(crate) fn in_app(run: impl FnOnce(&mut App) + 'static) -> Self {
        Self::InApp(Box::new(run))
    }
}

impl App {
    fn set_picked(&mut self, entry: &EntryId, field: String, value: Option<String>) {
        self.back();
        if let Some(entry) = self.pack.entry_by_id(entry) {
            self.set_field(&entry, field, value.map(KdlValue::from));
        }
    }

    pub(crate) fn press_on_the_page(&mut self, key: KeyEvent) {
        let shown = self.shown_page_mut();
        let asked = shown.page.press(key, shown.pack, shown.ui);
        match asked {
            Some(request) => self.carry_out(request),
            None => self.move_by_key(key.code),
        }
    }

    pub(crate) fn carry_out(&mut self, request: PageRequest) {
        match request {
            PageRequest::Nothing => {}
            PageRequest::Back => self.back(),
            PageRequest::Open(page) => self.open_page(page),
            PageRequest::ApplySetting { setting, choice } => self.apply_setting(setting, choice),
            PageRequest::DestinationPicked { moving, folder } => {
                self.set_destination(moving, folder);
            }
            PageRequest::Add {
                planned,
                side,
                addon,
                add_choices,
            } => self.add_confirmed(planned, side, addon, &add_choices),
            PageRequest::ChooseDestination => self.choose_destination(),
            PageRequest::OpenResult { is_without_asking } => self.open_result(is_without_asking),
            PageRequest::SubmitSearch { is_without_asking } => {
                if !self.open_typed_address() {
                    self.open_result(is_without_asking);
                }
            }
            PageRequest::SearchAsTyped => self.typed_into_add(false),
            PageRequest::Picked {
                entry,
                field,
                value,
            } => self.set_picked(&entry, field, value),
            PageRequest::ChooseSideOfTheAddition(written) => {
                self.choose_side(SideOf::Addition, written);
            }
            PageRequest::InApp(run) => run(self),
        }
    }
}
