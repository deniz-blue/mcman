use mcman_edit::{AllowedValue, Edit, Entry, EntryField, EntryId, FieldKind, FieldValue};
use mcman_types::Side;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::{
    app::{
        keys::moved, new_node::format_logo, App, Page, PickOption, SideOf, SideSetting,
        OVERWRITE_PROPERTY,
    },
    icons::Icon,
};

pub(crate) enum ValueOf {
    Field { id: EntryId, field: EntryField },
    Overwrite(EntryId),
    Side(SideOf),
}

pub(crate) struct ValueMenu {
    pub of: ValueOf,
    pub options: Vec<PickOption>,
    pub current: Option<usize>,
    pub selected: usize,
}

pub(crate) fn yes_or_no(yes: bool) -> &'static str {
    if yes {
        "yes"
    } else {
        "no"
    }
}

fn option(name: &str, note: &str, default: Option<&str>) -> PickOption {
    let is_default = default == Some(name);
    let note = match (is_default, note) {
        (true, "") => "default".to_owned(),
        (true, note) => format!("{note} (default)"),
        (false, note) => note.to_owned(),
    };

    PickOption {
        label: name.to_owned(),
        note,
        value: (!is_default).then(|| name.to_owned()),
        logos: Vec::new(),
    }
}

impl App {
    pub(crate) fn choose_for_field(&mut self, entry: &Entry, field: EntryField) {
        let choices: Vec<AllowedValue> = match &field.kind {
            FieldKind::Choice(choices) => choices.clone(),
            FieldKind::YesOrNo => vec![AllowedValue::new("yes", ""), AllowedValue::new("no", "")],
            _ => return,
        };
        let default = field.default.as_deref();
        let written = field.value.as_deref().or(default);
        let current = choices
            .iter()
            .position(|choice| Some(choice.name) == written);
        let options = choices
            .iter()
            .map(|choice| PickOption {
                logos: match Icon::of_platform_named(choice.name) {
                    Some(platform) => vec![Icon::Platform, platform],
                    None => format_logo(entry, &field, choice.name)
                        .into_iter()
                        .collect(),
                },
                ..option(choice.name, choice.meaning, default)
            })
            .collect();
        let id = entry.id.clone();

        self.value_menu = Some(ValueMenu {
            of: ValueOf::Field { id, field },
            options,
            current,
            selected: current.unwrap_or_default(),
        });
    }

    pub(crate) fn choose_overwrite(&mut self, entry: &Entry) {
        let lineage = Entry::lineage(&self.entries, &entry.id).unwrap_or_default();
        let inherited = lineage
            .iter()
            .rev()
            .skip(1)
            .find_map(|above| above.meta.overwrite);
        let unwritten = inherited.unwrap_or(true);
        let written = entry.meta.overwrite.unwrap_or(unwritten);
        let choices = [true, false];
        let current = choices.iter().position(|yes| *yes == written);
        let options = choices
            .map(|yes| option(yes_or_no(yes), "", Some(yes_or_no(unwritten))))
            .into();

        self.value_menu = Some(ValueMenu {
            of: ValueOf::Overwrite(entry.id.clone()),
            options,
            current,
            selected: current.unwrap_or_default(),
        });
    }

    pub(crate) fn choose_side(&mut self, of: SideOf, written: Option<SideSetting>) {
        let choices = self.document.side_choices();
        if choices.is_empty() {
            return;
        }
        let options = choices
            .iter()
            .map(|side| PickOption {
                label: side.map_or("inherit", |side| side.name()).to_owned(),
                note: String::new(),
                value: side.map(|side| side.name().to_owned()),
                logos: Vec::new(),
            })
            .collect();
        let selected = self.side_position(written);

        self.value_menu = Some(ValueMenu {
            of: ValueOf::Side(of),
            options,
            current: written.map(|_| selected),
            selected,
        });
    }

    fn side_position(&self, wanted: Option<SideSetting>) -> usize {
        let choices = self.document.side_choices();
        let position = |wanted| choices.iter().position(|side| *side == wanted);

        wanted
            .and_then(|SideSetting(side)| position(side))
            .or_else(|| position(Some(Side::Both)))
            .unwrap_or_default()
    }

    pub(crate) fn take_value(&mut self) {
        let Some(menu) = self.value_menu.take() else {
            return;
        };
        let Some(chosen) = menu.options.get(menu.selected).cloned() else {
            return;
        };
        match menu.of {
            ValueOf::Field { id, field } => {
                let value = chosen.value.map(|value| match field.kind {
                    FieldKind::YesOrNo => FieldValue::YesOrNo(value == "yes"),
                    _ => FieldValue::Text(value),
                });
                let name = field.name;
                self.edit(&Edit::SetField { id, name, value });
            }
            ValueOf::Overwrite(id) => {
                let value = chosen
                    .value
                    .map(|value| FieldValue::YesOrNo(value == "yes"));
                let name = OVERWRITE_PROPERTY.to_owned();
                self.edit(&Edit::SetField { id, name, value });
            }
            ValueOf::Side(of) => {
                let side = self.document.side_choices()[menu.selected];
                self.set_side(of, side);
            }
        }
    }

    fn set_side(&mut self, of: SideOf, side: Option<Side>) {
        match of {
            SideOf::Addition => {
                if let Some(Page::Confirm(confirm)) = self.page_mut() {
                    confirm.side = Some(SideSetting(side));
                }
            }
            SideOf::Entries(ids) => {
                let edits = ids.into_iter().map(|id| Edit::SetSide { id, side });
                self.edit_all(edits);
            }
        }
    }

    pub(crate) fn on_value_menu_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => {
                self.value_menu = None;
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l' | ' ') => self.take_value(),
            code => {
                let page_rows = self.page_rows;
                if let Some(menu) = &mut self.value_menu {
                    menu.selected = moved(menu.selected, code, menu.options.len(), page_rows);
                }
            }
        }
    }
}
