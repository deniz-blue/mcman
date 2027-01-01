use mcman_editing::addable::{kind_label, ADDABLE_KINDS};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    text::Span,
    Frame,
};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey, ENTER_OR_SPACE, LEFT, RIGHT},
    requests::PageRequest,
    setting_choice::SettingChoicePage,
    Page,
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
        bold,
        list::{label_row::LabelRow, text_row::TextRow, ItemList, ListPosition},
        results::source_icon,
    },
};

const GROUPS: [(&str, &[Setting]); 2] = [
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
];

const WIDEST: u16 = 64;

#[derive(Default)]
pub struct SettingsPage {
    pub selected: usize,
}

impl HasKeyTable for SettingsPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER_OR_SPACE,
            words: |_, _, _| Some("change"),
            run: Some(|page, _, ui| page.change(ui)),
        },
        PageKey {
            shortcuts: LEFT,
            words: |_, _, _| None,
            run: Some(|page, _, ui| page.step(-1, ui)),
        },
        PageKey {
            shortcuts: RIGHT,
            words: |_, _, _| None,
            run: Some(|page, _, ui| page.step(1, ui)),
        },
        PageKey::BACK,
    ]);
}

impl SettingsPage {
    fn rows() -> impl Iterator<Item = Setting> {
        GROUPS
            .into_iter()
            .flat_map(|(_, settings)| settings.iter().copied())
    }

    fn selected_setting(&self) -> Option<Setting> {
        Self::rows().nth(self.selected)
    }

    fn change(&self, ui: &Ui) -> PageRequest {
        let Some(setting) = self.selected_setting() else {
            return PageRequest::Nothing;
        };
        if !setting.opens_a_page() {
            return self.step(1, ui);
        }
        let selected = setting.chosen(&ui.settings, ui.icons());

        let page = SettingChoicePage { setting, selected };

        PageRequest::Open(Page::SettingChoice(Box::new(page)))
    }

    fn step(&self, by: isize, ui: &Ui) -> PageRequest {
        let Some(setting) = self.selected_setting() else {
            return PageRequest::Nothing;
        };
        if setting.opens_a_page() {
            return if by > 0 {
                self.change(ui)
            } else {
                PageRequest::Nothing
            };
        }
        let count = setting.choices().len();
        let chosen = setting.chosen(&ui.settings, ui.icons());
        let next = (chosen as isize + by).rem_euclid(count as isize);

        PageRequest::ApplySetting {
            setting,
            choice: next as usize,
        }
    }

    pub(crate) fn narrowed(area: Rect) -> Rect {
        Rect {
            width: area.width.min(WIDEST),
            ..area
        }
    }

    fn list(ui: &Ui) -> ItemList {
        let mut list = ItemList::default();
        let mut index = 0;

        for (heading, settings) in GROUPS {
            if index > 0 {
                list.push(TextRow::blank());
            }
            list.push(TextRow::new(Span::styled(heading, bold())));
            for &setting in settings {
                let value = setting.choices()[setting.chosen(&ui.settings, ui.icons())];
                let mark = setting.opens_a_page().then_some(Icon::Next);
                let row = LabelRow::new(index, format!("  {}", setting.label()))
                    .with_field(value, mark)
                    .with_below(Span::styled(example(ui, setting), ui.colors.dim), 2);
                list.push(row);
                index += 1;
            }
        }

        list
    }
}

impl PageBehaviour for SettingsPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::List {
            selected: &mut self.selected,
            length: Self::rows().count(),
        })
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        _pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let list = Self::list(ui).at(ListPosition::Selected(self.selected));
        frame.render_stateful_widget(list, Self::narrowed(area), ui);

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(Icon::Settings, "settings", Go::Depth(depth)));
    }

    fn choose_selected_row(&mut self, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        Self::KEYS.press(self, KeyEvent::from(KeyCode::Enter), pack, ui)
    }

    fn rows_per_notch(&self) -> isize {
        1
    }
}

impl App {
    pub(crate) fn apply_setting(&mut self, setting: Setting, choice: usize) {
        setting.choose(&mut self.ui.settings, choice);
        self.save_settings();
        self.keeping_the_selected_entry(Self::reread);
        self.ui.apply_picture_setting();
    }

    fn save_settings(&mut self) {
        let Some(file) = &self.settings_file else {
            return;
        };
        if let Err(error) = self.ui.settings.save(file) {
            self.ui.complain(format!("settings not saved: {error}"));
        }
    }
}

pub(crate) fn icons_in(icons: IconSet) -> String {
    let parts = [
        icons.before(Icon::FolderOpen, "mods/"),
        icons.icon(Icon::Box).to_owned(),
        icons.icon(Icon::CurseForge).to_owned(),
        icons.icon(Icon::Git).to_owned(),
        icons.icon(Icon::Newer).to_owned(),
    ];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();

    parts.join(" ")
}

fn example(ui: &Ui, setting: Setting) -> String {
    let icons = ui.icons();
    let chosen = setting.chosen(&ui.settings, ui.icons());
    let then = icons.icon(Icon::Next);

    match (setting, chosen) {
        (Setting::Icons, _) => icons_in(icons),
        (Setting::Versions, 0) => "6.0.10".to_owned(),
        (Setting::Versions, _) => "tu1NUnTE".to_owned(),
        (Setting::Sort, 0) => "sodium, create, iris".to_owned(),
        (Setting::Sort, _) => "create, iris, sodium".to_owned(),
        (Setting::AddFrom, choice) => {
            let source = ADDABLE_KINDS[choice];
            let source = if icons.has_pictures() {
                icons.before(source_icon(source), kind_label(source))
            } else {
                kind_label(source).to_owned()
            };

            format!("a {then} {source}")
        }
        (Setting::Saving, 0) => format!("ctrl+s {then} changes {then} {}", icons.icon(Icon::Save)),
        (Setting::Saving, _) => format!("ctrl+s {then} {}", icons.icon(Icon::Save)),
        (Setting::Mouse, 0) => "click, wheel".to_owned(),
        (Setting::Mouse, _) => "keys only".to_owned(),
        (Setting::Images, 0) if ui.pictures.are_shown() => "icons, galleries".to_owned(),
        (Setting::Images, 0) => String::new(),
        (Setting::Images, _) => "names only".to_owned(),
    }
}
