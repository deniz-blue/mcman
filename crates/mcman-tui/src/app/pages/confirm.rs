use mcman_edit::{addon_name, entry_name};
use mcman_editing::{additions::PlannedAddons, find::SearchResult};
use mcman_model::addons::AddonSource;
use mcman_types::Side;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    text::{Line, Span},
    Frame,
};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    destination::path_text,
    keys::{KeyTable, PageKey, ENTER_OR_SPACE},
    requests::PageRequest,
    AddChoices, SideSetting,
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        jobs::Awaited,
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    hits::ClickTarget,
    icons::Icon,
    view::{
        bold,
        list::{
            button_row::ButtonRow, label_row::LabelRow, text_row::TextRow, ItemList, ListPosition,
        },
        results::downloads,
        tree::source_value,
    },
};

pub struct ConfirmPage {
    pub found: SearchResult,
    pub addon: AddonSource,
    pub(crate) add_choices: AddChoices,
    pub plan: Option<Result<PlannedAddons, String>>,
    pub(crate) awaited: Awaited<Result<PlannedAddons, String>>,
    pub side: Option<SideSetting>,
    pub selected: usize,
    pub adds_when_planned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmRow {
    Into,
    Side,
    Add,
}

impl HasKeyTable for ConfirmPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER_OR_SPACE,
            words: |page, pack, _| {
                page.selected_row(pack).map(|row| match row {
                    ConfirmRow::Add => "add",
                    ConfirmRow::Into | ConfirmRow::Side => "change",
                })
            },
            run: Some(|page, pack, _| page.activate(pack)),
        },
        PageKey::BACK,
    ]);
}

impl ConfirmPage {
    fn rows(&self, pack: &KnownPack) -> Vec<ConfirmRow> {
        let mut rows = vec![ConfirmRow::Into];
        if !pack.document.side_choices().is_empty() {
            rows.push(ConfirmRow::Side);
        }
        if !matches!(self.plan, Some(Err(_))) {
            rows.push(ConfirmRow::Add);
        }

        rows
    }

    fn selected_row(&self, pack: &KnownPack) -> Option<ConfirmRow> {
        self.rows(pack).get(self.selected).copied()
    }

    fn activate(&mut self, pack: &KnownPack) -> PageRequest {
        match self.selected_row(pack) {
            Some(ConfirmRow::Add) => self.add(),
            Some(ConfirmRow::Into) => PageRequest::ChooseDestination,
            Some(ConfirmRow::Side) => {
                PageRequest::ChooseSideOfTheAddition(Some(SideSetting(self.side_to_add())))
            }
            None => PageRequest::Nothing,
        }
    }

    fn add(&mut self) -> PageRequest {
        match &self.plan {
            None => {
                self.adds_when_planned = true;
                PageRequest::Nothing
            }
            Some(Err(_)) => PageRequest::Nothing,
            Some(Ok(planned)) => PageRequest::Add {
                planned: planned.clone(),
                side: self.side,
                addon: self.addon.clone(),
                add_choices: self.add_choices.clone(),
            },
        }
    }

    pub(crate) fn await_plan(
        &mut self,
        asked: Result<Awaited<Result<PlannedAddons, String>>, String>,
    ) {
        (self.awaited, self.plan) = match asked {
            Ok(awaited) => (awaited, None),
            Err(refused) => (Awaited::default(), Some(Err(refused))),
        };
    }

    fn take_plan(&mut self, planned: Result<PlannedAddons, String>) -> PageRequest {
        if let Ok(planned) = &planned {
            self.add_choices.take_the_kind_of(planned);
        }
        self.plan = Some(planned);
        let was_waiting = self.adds_when_planned;
        self.adds_when_planned = false;

        if was_waiting {
            self.add()
        } else {
            PageRequest::Nothing
        }
    }

    fn side_to_add(&self) -> Option<Side> {
        self.side.map_or_else(
            || match &self.plan {
                Some(Ok(planned)) => planned
                    .iter()
                    .flatten()
                    .find_map(|planned| planned.addition.addon.meta.side),
                None | Some(Err(_)) => self.addon.kind().runs_only_on(),
            },
            |SideSetting(side)| side,
        )
    }

    fn list(&self, pack: &KnownPack, ui: &Ui) -> ItemList {
        let icons = ui.icons();
        let found = &self.found;
        let title = icons.before(Icon::Box, &found.project.title);
        let mut list = ItemList::default();
        list.push(TextRow::new(Span::styled(title, bold())));
        if !found.project.summary.is_empty() {
            let description = found.project.summary.replace(['\r', '\n'], " ");
            list.push(TextRow::new(description));
        }
        if let Some(downloads) = downloads(ui, found) {
            list.push(TextRow::new(Span::styled(downloads, ui.colors.dim)));
        }
        list.push(TextRow::blank());
        let kind = self.addon.kind();
        let mut source = labelled(ui, "source", "");
        source
            .spans
            .extend(source_value(ui, kind, &entry_name(&self.addon), false).spans);
        list.push(TextRow::new(source));
        match &self.plan {
            None => list.push(field(ui, "version", icons.icon(Icon::Busy))),
            Some(Ok(planned)) => push_planned(&mut list, ui, planned),
            Some(Err(error)) => {
                let error = icons.before(Icon::Error, error);
                list.push(TextRow::new(Span::styled(error, ui.colors.bad)));
            }
        }
        list.push(TextRow::blank());
        self.push_choices(&mut list, pack, ui);

        list
    }

    fn push_choices(&self, list: &mut ItemList, pack: &KnownPack, ui: &Ui) {
        let icons = ui.icons();

        for (index, row) in self.rows(pack).into_iter().enumerate() {
            if row == ConfirmRow::Add {
                list.push(TextRow::blank());
            }
            match row {
                ConfirmRow::Into => {
                    let folder = self.add_choices.kind.install_folder(self.addon.kind());
                    let source = self.add_choices.source;
                    let place = self.add_choices.place(pack, folder, source);
                    let lineage = place.holders(&pack.entries);
                    let path = Line::from(path_text(ui, &lineage, folder));

                    let row = LabelRow::new(index, labelled(ui, "into", ""));
                    list.push(row.with_field_after_the_label(path, Some(Icon::Next)));
                }
                ConfirmRow::Side => {
                    let side = self
                        .side_to_add()
                        .map_or("inherit", |side| side.name())
                        .to_owned();

                    let row = LabelRow::new(index, labelled(ui, "side", ""));
                    list.push(row.with_field_after_the_label(side, Some(Icon::Opened)));
                }
                ConfirmRow::Add => {
                    let add = if self.adds_when_planned {
                        format!("Add {}", icons.icon(Icon::Busy))
                    } else {
                        "Add".to_owned()
                    };

                    list.push(ButtonRow {
                        index,
                        words: add.into(),
                    });
                }
            }
        }
    }
}

impl PageBehaviour for ConfirmPage {
    fn receive(&mut self) -> PageRequest {
        match self.awaited.take_if_arrived() {
            Some(planned) => self.take_plan(planned),
            None => PageRequest::Nothing,
        }
    }

    fn movable(&mut self, pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = self.rows(pack).len();

        Some(Movable::List {
            selected: &mut self.selected,
            length,
        })
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let list = self
            .list(pack, ui)
            .at(ListPosition::Selected(self.selected));
        frame.render_stateful_widget(list, area, ui);

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        let title = &self.found.project.title;
        let label = if crumbs.last().is_some_and(|last| &last.label == title) {
            "add".to_owned()
        } else {
            title.clone()
        };
        crumbs.push(crumb(None, label, Go::Depth(depth)));
    }

    fn choose_selected_row(&mut self, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        Self::KEYS.press(self, KeyEvent::from(KeyCode::Enter), pack, ui)
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn value_menu_anchor(&self) -> Option<ClickTarget> {
        Some(ClickTarget::Item(self.selected))
    }
}

fn labelled(ui: &Ui, label: &str, value: impl Into<Span<'static>>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<9}"), ui.colors.dim),
        value.into(),
    ])
}

fn field(ui: &Ui, label: &str, value: impl Into<Span<'static>>) -> TextRow {
    TextRow::new(labelled(ui, label, value))
}

fn push_planned(list: &mut ItemList, ui: &Ui, planned: &PlannedAddons) {
    let icons = ui.icons();
    let mut addons = planned.iter().flatten();
    let version = addons
        .next()
        .and_then(|planned| planned.addition.version_number.clone())
        .map_or_else(|| Span::styled("latest", ui.colors.dim), Span::raw);
    list.push(field(ui, "version", version));
    let mut label = "with";

    for planned in addons {
        let name = icons.before(Icon::Box, &addon_name(&planned.addition.addon));
        list.push(field(ui, label, name));
        label = "";
    }
    let unavailable: Vec<&str> = planned
        .iter()
        .filter_map(|item| item.as_ref().err().map(String::as_str))
        .collect();
    if !unavailable.is_empty() {
        let missing = format!("no version of {}", unavailable.join(", "));
        let missing = icons.before(Icon::Error, &missing);
        list.push(TextRow::new(Span::styled(missing, ui.colors.bad)));
    }
}
