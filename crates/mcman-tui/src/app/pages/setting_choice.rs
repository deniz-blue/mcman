use mcman_editing::source_kind::SourceKind;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    text::Span,
    Frame,
};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey, ENTER_OR_SPACE},
    requests::PageRequest,
    settings::{icons_in, SettingsPage},
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    icons::{Icon, IconSet},
    settings::Setting,
    view::{
        list::{label_row::LabelRow, ItemList, ListPosition},
        results::source_icon,
    },
};

pub struct SettingChoicePage {
    pub setting: Setting,
    pub selected: usize,
}

impl HasKeyTable for SettingChoicePage {
    const KEYS: KeyTable<Self> = KeyTable(&[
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
}

impl SettingChoicePage {
    fn list(&self, ui: &Ui) -> ItemList {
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
                let mut row = LabelRow::new(index, name);
                if index == chosen {
                    let mark = Span::styled(icons.icon(Icon::Chosen), ui.colors.accent);
                    row = row.with_words(mark);
                }
                if setting == Setting::Icons {
                    let sample = icons_in(IconSet::ALL[index]);
                    row = row.with_below(Span::styled(sample, ui.colors.dim), 2);
                }

                row
            })
            .collect()
    }
}

impl PageBehaviour for SettingChoicePage {
    fn movable(&mut self, _pack: &KnownPack, ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::List {
            length: ui.offered_choices(self.setting).len(),
            selected: &mut self.selected,
        })
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        _pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let list = self.list(ui).at(ListPosition::Selected(self.selected));
        frame.render_stateful_widget(list, SettingsPage::narrowed(area), ui);

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(None, self.setting.label(), Go::Depth(depth)));
    }

    fn choose_selected_row(&mut self, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        Self::KEYS.press(self, KeyEvent::from(KeyCode::Enter), pack, ui)
    }

    fn rows_per_notch(&self) -> isize {
        1
    }
}
