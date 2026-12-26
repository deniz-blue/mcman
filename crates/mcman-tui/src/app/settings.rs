use crate::{
    app::{App, Page},
    settings::Setting,
};

pub(crate) fn groups() -> [(&'static str, &'static [Setting]); 2] {
    [
        (
            "Display",
            &[
                Setting::Icons,
                Setting::Images,
                Setting::Versions,
                Setting::Sort,
            ],
        ),
        (
            "Behaviour",
            &[Setting::AddFrom, Setting::Saving, Setting::Mouse],
        ),
    ]
}

impl App {
    pub(crate) fn setting_rows(&self) -> Vec<Setting> {
        groups()
            .into_iter()
            .flat_map(|(_, settings)| settings.iter().copied())
            .collect()
    }

    fn selected_setting(&self) -> Option<Setting> {
        let Page::Settings { selected } = self.page() else {
            return None;
        };

        self.setting_rows().get(*selected).copied()
    }

    pub(crate) fn activate_setting(&mut self) {
        let Some(setting) = self.selected_setting() else {
            return;
        };
        match setting.opens_a_page() {
            true => {
                let selected = setting.chosen(&self.settings, self.icons());
                self.open_page(Page::Choice { setting, selected });
            }
            false => self.cycle_setting(1),
        }
    }

    pub(crate) fn cycle_setting(&mut self, by: isize) {
        let Some(setting) = self.selected_setting() else {
            return;
        };
        if setting.opens_a_page() {
            if by > 0 {
                self.activate_setting();
            }
            return;
        }
        let count = setting.choices().len();
        let chosen = setting.chosen(&self.settings, self.icons());
        let next = (chosen as isize + by).rem_euclid(count as isize);

        self.choose(setting, next as usize);
    }

    pub(crate) fn choose(&mut self, setting: Setting, choice: usize) {
        setting.choose(&mut self.settings, choice);
        self.save_settings();
        self.keeping_the_selected_entry(Self::reread);
        self.apply_picture_setting();
    }
}
