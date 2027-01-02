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

pub(crate) enum PageReply {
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
        value: Option<String>,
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

impl PageReply {
    pub(crate) fn in_app(run: impl FnOnce(&mut App) + 'static) -> Self {
        Self::InApp(Box::new(run))
    }
}

impl App {
    fn set_picked(&mut self, entry: &EntryId, field: String, value: Option<String>) {
        self.back();
        if let Some(entry) = self.pack.entry_by_id(entry) {
            self.set_field(&entry, field, value);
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

    pub(crate) fn carry_out(&mut self, request: PageReply) {
        match request {
            PageReply::Nothing => {}
            PageReply::Back => self.back(),
            PageReply::Open(page) => self.open_page(page),
            PageReply::ApplySetting { setting, choice } => self.apply_setting(setting, choice),
            PageReply::DestinationPicked { moving, folder } => {
                self.set_destination(moving, folder);
            }
            PageReply::Add {
                planned,
                side,
                addon,
                add_choices,
            } => self.add_confirmed(planned, side, addon, &add_choices),
            PageReply::ChooseDestination => self.choose_destination(),
            PageReply::OpenResult { is_without_asking } => self.open_result(is_without_asking),
            PageReply::SubmitSearch { is_without_asking } => {
                if !self.open_typed_address() {
                    self.open_result(is_without_asking);
                }
            }
            PageReply::SearchAsTyped => self.typed_into_add(false),
            PageReply::SaveUnderTheTypedName => self.save_under_the_typed_name(),
            PageReply::ConfirmSave => self.confirm_save(),
            PageReply::Picked {
                entry,
                field,
                value,
            } => self.set_picked(&entry, field, value),
            PageReply::ChooseSideOfTheAddition(written) => {
                self.choose_side(SideOf::Addition, written);
            }
            PageReply::OnTheTree(key) => self.press_on_the_tree(key),
            PageReply::Run(command) => command.run_if_allowed(self),
            PageReply::BackAndRun(command) => {
                self.back();
                command.run_if_allowed(self);
            }
            PageReply::RunOnTheOpenedEntry(command) => {
                if let Some(entry) = self.entry_on_page() {
                    command.run(self, Screen::EntryPage(&entry));
                }
            }
            PageReply::ActOnEntryPageRow(index) => {
                if let Some(entry) = self.entry_on_page() {
                    self.act_on_page_row(&entry, index);
                }
            }
            PageReply::LeaveTheChooser => self.leave_the_chooser(),
            PageReply::TakeTheChooserRow => self.take_choice(),
            PageReply::KillTheGame => self.kill_the_game(),
            PageReply::ActivatePlayFocus => self.activate_play_focus(),
            PageReply::SetField {
                entry,
                field,
                value,
            } => {
                if let Some(entry) = self.pack.entry_by_id(&entry) {
                    self.set_field(&entry, field, value);
                }
            }
            PageReply::OpenCommandPalette => self.open_command_palette(),
            PageReply::OpenRow => self.open_row(),
            PageReply::SetOpen { id, open } => self.set_open(&id, open),
            PageReply::ChooseFromTheAddMenu {
                choice,
                container,
                place,
            } => self.add_chosen(choice, &container, place),
            PageReply::WriteName(name) => self.write_name(&name),
            PageReply::TakeBackTheUnnamed { undo_to } => self.take_back_the_unnamed(undo_to),
            PageReply::InApp(run) => run(self),
        }
    }
}
