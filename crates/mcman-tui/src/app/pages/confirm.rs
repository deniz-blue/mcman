use mcman_edit::{entry_name, InsertionPoint};
use mcman_editing::{additions::PlannedAddons, find::SearchResult, source_kind::SourceKind};
use mcman_model::{
    addons::{AddonKind, AddonSource},
    project_kind::ProjectKind,
};
use mcman_types::Side;
use ratatui::text::{Line, Span};

use super::{
    destination::path_text,
    keys::{KeyTable, PageKey, ENTER_OR_SPACE},
    requests::PageRequest,
    AddPage, SideSetting,
};
use crate::{
    app::{movement::Movable, pack::KnownPack, tree::TreePage, ui::Ui},
    icons::Icon,
    view::{
        bold,
        list::{blank, ListItem},
        results::downloads,
        tree::source_value,
    },
};

pub struct ConfirmPage {
    pub found: SearchResult,
    pub addon: AddonSource,
    pub plan: Option<Result<PlannedAddons, String>>,
    pub generation: u64,
    pub side: Option<SideSetting>,
    pub selected: usize,
    pub adds_when_planned: bool,
}

pub(crate) struct Placement {
    pub folder: &'static str,
    pub place: InsertionPoint,
}

impl Placement {
    pub(crate) fn of(
        addon: AddonKind,
        add: Option<&AddPage>,
        pack: &KnownPack,
        tree: &TreePage,
    ) -> Self {
        let kind = add.map_or(ProjectKind::Mod, |add| add.kind);
        let folder = kind.install_folder(addon);
        let place = match add {
            Some(add) => add.place(pack, tree, folder, add.source().addon_kind()),
            None => pack.place_for(
                tree.anchor_for_placing(pack),
                folder,
                SourceKind::Modrinth.addon_kind(),
            ),
        };

        Self { folder, place }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmRow {
    Into,
    Side,
    Add,
}

impl ConfirmPage {
    pub(crate) const KEYS: KeyTable<Self> = KeyTable(&[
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

    pub(crate) fn movable(&mut self, pack: &KnownPack) -> Movable<'_> {
        let length = self.rows(pack).len();

        Movable::List {
            selected: &mut self.selected,
            length,
        }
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
            },
        }
    }

    pub(crate) fn take_plan(&mut self, planned: Result<PlannedAddons, String>) -> PageRequest {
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
                Some(Ok(planned)) => planned.iter().flatten().find_map(|addon| addon.side),
                None | Some(Err(_)) => self.addon.kind().runs_only_on(),
            },
            |SideSetting(side)| side,
        )
    }

    pub(crate) fn items(&self, pack: &KnownPack, ui: &Ui, placement: &Placement) -> Vec<ListItem> {
        let icons = ui.icons();
        let found = &self.found;
        let title = icons.before(Icon::Box, &found.title);
        let mut items = vec![ListItem::text(Span::styled(title, bold()))];
        if !found.description.is_empty() {
            let description = found.description.replace(['\r', '\n'], " ");
            items.push(ListItem::text(description));
        }
        if let Some(downloads) = downloads(ui, found) {
            items.push(ListItem::text(Span::styled(downloads, ui.colors.dim)));
        }
        items.push(blank());
        let kind = self.addon.kind();
        let mut source = labelled(ui, "source", "");
        source
            .spans
            .extend(source_value(ui, kind, &entry_name(&self.addon), false).spans);
        items.push(ListItem::text(source));
        match &self.plan {
            None => items.push(field(ui, "version", icons.icon(Icon::Busy))),
            Some(Ok(planned)) => items.extend(planned_items(ui, planned)),
            Some(Err(error)) => {
                let error = icons.before(Icon::Error, error);
                items.push(ListItem::text(Span::styled(error, ui.colors.bad)));
            }
        }
        items.push(blank());
        items.extend(self.row_items(pack, ui, placement));

        items
    }

    fn row_items(&self, pack: &KnownPack, ui: &Ui, placement: &Placement) -> Vec<ListItem> {
        let icons = ui.icons();
        let mut items = Vec::new();

        for (index, row) in self.rows(pack).into_iter().enumerate() {
            if row == ConfirmRow::Add {
                items.push(blank());
            }
            items.push(match row {
                ConfirmRow::Into => {
                    let folder = placement.folder;
                    let lineage = pack.destination_lineage(&placement.place, folder);
                    let path = Line::from(path_text(ui, &lineage, folder));

                    ListItem::choice(index, labelled(ui, "into", ""))
                        .with_field_after_the_title(path, Some(Icon::Next))
                }
                ConfirmRow::Side => {
                    let side = self
                        .side_to_add()
                        .map_or("inherit", |side| side.name())
                        .to_owned();

                    ListItem::choice(index, labelled(ui, "side", ""))
                        .with_field_after_the_title(side, Some(Icon::Opened))
                }
                ConfirmRow::Add => {
                    let add = if self.adds_when_planned {
                        format!("Add {}", icons.icon(Icon::Busy))
                    } else {
                        "Add".to_owned()
                    };

                    ListItem::button(index, add)
                }
            });
        }

        items
    }
}

fn labelled(ui: &Ui, label: &str, value: impl Into<Span<'static>>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<9}"), ui.colors.dim),
        value.into(),
    ])
}

fn field(ui: &Ui, label: &str, value: impl Into<Span<'static>>) -> ListItem {
    ListItem::text(labelled(ui, label, value))
}

fn planned_items(ui: &Ui, planned: &PlannedAddons) -> Vec<ListItem> {
    let icons = ui.icons();
    let mut addons = planned.iter().flatten();
    let version = addons
        .next()
        .and_then(|addon| addon.version.clone())
        .map_or_else(|| Span::styled("latest", ui.colors.dim), Span::raw);
    let mut items = vec![field(ui, "version", version)];
    let mut label = "with";

    for addon in addons {
        let name = icons.before(Icon::Box, &addon.title);
        items.push(field(ui, label, name));
        label = "";
    }
    let unavailable: Vec<&str> = planned
        .iter()
        .filter_map(|item| item.as_ref().err().map(String::as_str))
        .collect();
    if !unavailable.is_empty() {
        let missing = format!("no version of {}", unavailable.join(", "));
        let missing = icons.before(Icon::Error, &missing);
        items.push(ListItem::text(Span::styled(missing, ui.colors.bad)));
    }

    items
}
