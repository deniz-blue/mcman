use kdl::KdlValue;
use mcman_edit::{EntryId, InsertionPoint};
use mcman_editing::additions::PlannedAddons;
use mcman_model::addons::AddonSource;
use ratatui::crossterm::event::KeyEvent;

use super::{AddChoices, MenuChoice, Page, SideOf, SideSetting};
use crate::{
    app::{
        commands::{Screen, UserCommand},
        tree::TreeKey,
        App,
    },
    settings::Setting,
};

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
    SaveUnderTheTypedName,
    ConfirmSave,
    Picked {
        entry: EntryId,
        field: String,
        value: Option<String>,
    },
    ChooseSideOfTheAddition(Option<SideSetting>),
    OnTheTree(TreeKey),
    Run(&'static UserCommand),
    BackAndRun(&'static UserCommand),
    RunOnTheOpenedEntry(&'static UserCommand),
    ActOnEntryPageRow(usize),
    LeaveTheChooser,
    TakeTheChooserRow,
    KillTheGame,
    ActivatePlayFocus,
    SetField {
        entry: EntryId,
        field: String,
        value: Option<KdlValue>,
    },
    OpenCommandPalette,
    OpenRow,
    SetOpen {
        id: EntryId,
        open: bool,
    },
    ChooseFromTheAddMenu {
        choice: MenuChoice,
        container: EntryId,
        place: InsertionPoint,
    },
    WriteName(String),
    TakeBackTheUnnamed {
        undo_to: usize,
    },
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
            PageRequest::SaveUnderTheTypedName => self.save_under_the_typed_name(),
            PageRequest::ConfirmSave => self.confirm_save(),
            PageRequest::Picked {
                entry,
                field,
                value,
            } => self.set_picked(&entry, field, value),
            PageRequest::ChooseSideOfTheAddition(written) => {
                self.choose_side(SideOf::Addition, written);
            }
            PageRequest::OnTheTree(key) => self.press_on_the_tree(key),
            PageRequest::Run(command) => command.run_if_allowed(self),
            PageRequest::BackAndRun(command) => {
                self.back();
                command.run_if_allowed(self);
            }
            PageRequest::RunOnTheOpenedEntry(command) => {
                if let Some(entry) = self.entry_on_page() {
                    command.run(self, Screen::EntryPage(&entry));
                }
            }
            PageRequest::ActOnEntryPageRow(index) => {
                if let Some(entry) = self.entry_on_page() {
                    self.act_on_page_row(&entry, index);
                }
            }
            PageRequest::LeaveTheChooser => self.leave_the_chooser(),
            PageRequest::TakeTheChooserRow => self.take_choice(),
            PageRequest::KillTheGame => self.kill_the_game(),
            PageRequest::ActivatePlayFocus => self.activate_play_focus(),
            PageRequest::SetField {
                entry,
                field,
                value,
            } => {
                if let Some(entry) = self.pack.entry_by_id(&entry) {
                    self.set_field(&entry, field, value);
                }
            }
            PageRequest::OpenCommandPalette => self.open_command_palette(),
            PageRequest::OpenRow => self.open_row(),
            PageRequest::SetOpen { id, open } => self.set_open(&id, open),
            PageRequest::ChooseFromTheAddMenu {
                choice,
                container,
                place,
            } => self.add_chosen(choice, &container, place),
            PageRequest::WriteName(name) => self.write_name(&name),
            PageRequest::TakeBackTheUnnamed { undo_to } => self.take_back_the_unnamed(undo_to),
            PageRequest::InApp(run) => run(self),
        }
    }
}
