use mcman_edit::EntryId;
use mcman_editing::additions::PlannedAddons;
use mcman_model::addons::AddonSource;
use ratatui::crossterm::event::KeyCode;

use super::{
    confirm::ConfirmPage, destination::DestinationPage, details::DetailsPage,
    findings::FindingsPage, help::HelpPage, preview::PreviewPage,
    setting_choice::SettingChoicePage, settings::SettingsPage, Page, SideOf, SideSetting,
};
use crate::{
    app::{pack::KnownPack, ui::Ui, App},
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
    },
    ChooseDestination,
    ChooseSideOfTheAddition(Option<SideSetting>),
}

impl Page {
    fn press(&mut self, code: KeyCode, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        match self {
            Self::Confirm(page) => ConfirmPage::KEYS.press(page, code, pack, ui),
            Self::Destination(page) => DestinationPage::KEYS.press(page, code, pack, ui),
            Self::Settings(page) => SettingsPage::KEYS.press(page, code, pack, ui),
            Self::SettingChoice(page) => SettingChoicePage::KEYS.press(page, code, pack, ui),
            Self::Help(page) => HelpPage::KEYS.press(page, code, pack, ui),
            Self::Findings(page) => FindingsPage::KEYS.press(page, code, pack, ui),
            Self::Details(page) => DetailsPage::KEYS.press(page, code, pack, ui),
            Self::Preview(page) => PreviewPage::KEYS.press(page, code, pack, ui),
            Self::Tree
            | Self::Entry(_)
            | Self::AddMenu(_)
            | Self::Naming(_)
            | Self::Play(_)
            | Self::Pick(_)
            | Self::Project(_)
            | Self::Add(_)
            | Self::Choose(_)
            | Self::Diff { .. }
            | Self::Commands(_)
            | Self::SaveAs(_) => None,
        }
    }
}

impl App {
    pub(crate) fn press_on_the_page(&mut self, code: KeyCode) {
        let asked = self
            .pages
            .last_mut()
            .and_then(|page| page.press(code, &self.pack, &mut self.ui));
        match asked {
            Some(request) => self.carry_out(request),
            None => self.move_by_key(code),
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
            } => self.add_confirmed(planned, side, addon),
            PageRequest::ChooseDestination => self.choose_destination(),
            PageRequest::ChooseSideOfTheAddition(written) => {
                self.choose_side(SideOf::Addition, written);
            }
        }
    }

    fn apply_setting(&mut self, setting: Setting, choice: usize) {
        setting.choose(&mut self.ui.settings, choice);
        self.ui.save_settings();
        self.keeping_the_selected_entry(Self::reread);
        self.ui.apply_picture_setting();
    }
}
