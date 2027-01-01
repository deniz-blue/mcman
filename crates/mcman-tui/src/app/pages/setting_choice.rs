use mcman_editing::source_kind::SourceKind;
use ratatui::text::Span;

use super::{
    keys::{KeyTable, PageKey, ENTER_OR_SPACE},
    requests::PageRequest,
    settings::icons_in,
};
use crate::{
    app::{movement::Movable, ui::Ui},
    icons::{Icon, IconSet},
    settings::Setting,
    view::{list::ListItem, results::source_icon},
};

pub struct SettingChoicePage {
    pub setting: Setting,
    pub selected: usize,
}

impl SettingChoicePage {
    pub(crate) const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER_OR_SPACE,
            words: |_, _, _| Some("choose"),
            run: Some(|page, _, _| PageRequest::ApplySetting {
                setting: page.setting,
                choice: page.selected,
            }),
        },
        PageKey::BACK,
    ]);

    pub(crate) fn movable(&mut self, ui: &Ui) -> Movable<'_> {
        Movable::List {
            length: ui.offered_choices(self.setting).len(),
            selected: &mut self.selected,
        }
    }

    pub(crate) fn items(&self, ui: &Ui) -> Vec<ListItem> {
        let setting = self.setting;
        let icons = ui.icons();
        let chosen = setting.chosen(&ui.settings, ui.icons());

        ui.offered_choices(setting)
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let name = match setting {
                    Setting::AddFrom if icons.has_pictures() => {
                        icons.before(source_icon(SourceKind::ALL[index]), name)
                    }
                    Setting::AddFrom
                    | Setting::Icons
                    | Setting::Versions
                    | Setting::Sort
                    | Setting::Saving
                    | Setting::Mouse
                    | Setting::Images => name.to_owned(),
                };
                let mut item = ListItem::choice(index, name);
                if index == chosen {
                    let mark = Span::styled(icons.icon(Icon::Chosen), ui.colors.accent);
                    item = item.with_value(mark);
                }
                if setting == Setting::Icons {
                    let sample = icons_in(IconSet::ALL[index]);
                    item = item.with_below(Span::styled(sample, ui.colors.dim), 2);
                }

                item
            })
            .collect()
    }
}
