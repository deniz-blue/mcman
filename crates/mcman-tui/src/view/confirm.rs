use mcman_edit::{entry_name, Entry, EntryKind};
use mcman_editing::{additions::PlannedAddons, source_kind::SourceKind};
use mcman_model::project_kind::ProjectKind;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::{App, ConfirmPage, ConfirmRow, Page},
    icons::{Icon, IconSet},
    view::{
        after_icon, bold,
        list::{self, blank, ListItem},
        results::downloads,
        tree::source_value,
    },
};

fn folder_label(app: &App, entry: &Entry) -> Vec<Span<'static>> {
    let icons = app.icons();
    let name = match entry.name.as_str() {
        "." => "./".to_owned(),
        name => format!("{}/", name.trim_start_matches("./").trim_end_matches('/')),
    };
    let mut label = match (entry.kind, icons) {
        (EntryKind::Group, _) => after_icon(app, Icon::Group, &entry.name),
        (_, IconSet::Plain) => vec![Span::raw(name)],
        _ => after_icon(app, Icon::FolderOpen, &name),
    };
    label.extend(
        entry
            .side
            .own
            .map(|side| Span::raw(format!(" ({})", side.name()))),
    );

    label
}

fn path_text(app: &App, lineage: &[&Entry], folder: &str) -> Vec<Span<'static>> {
    let icons = app.icons();
    let parts: Vec<Vec<Span>> = lineage
        .iter()
        .map(|entry| folder_label(app, entry))
        .collect();

    match (parts.is_empty(), folder) {
        (false, _) => parts.join(&Span::raw(format!(" {} ", icons.icon(Icon::Next)))),
        (true, "") => after_icon(app, Icon::FolderOpen, "./"),
        (true, folder) => after_icon(app, Icon::FolderOpen, &format!("{folder}/")),
    }
}

fn labelled(app: &App, label: &str, value: impl Into<Span<'static>>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<9}"), app.colors.dim),
        value.into(),
    ])
}

fn field(app: &App, label: &str, value: impl Into<Span<'static>>) -> ListItem {
    ListItem::text(labelled(app, label, value))
}

fn planned_items(app: &App, planned: &PlannedAddons) -> Vec<ListItem> {
    let icons = app.icons();
    let mut addons = planned.iter().flatten();
    let version = addons
        .next()
        .and_then(|addon| addon.version.clone())
        .map_or_else(|| Span::styled("latest", app.colors.dim), Span::raw);
    let mut items = vec![field(app, "version", version)];
    let mut label = "with";

    for addon in addons {
        let name = icons.before(Icon::Box, &addon.title);
        items.push(field(app, label, name));
        label = "";
    }
    let unavailable: Vec<&str> = planned
        .iter()
        .filter_map(|item| item.as_ref().err().map(String::as_str))
        .collect();
    if !unavailable.is_empty() {
        let missing = format!("no version of {}", unavailable.join(", "));
        let missing = icons.before(Icon::Error, &missing);
        items.push(ListItem::text(Span::styled(missing, app.colors.bad)));
    }

    items
}

fn items(app: &App, page: &ConfirmPage) -> Vec<ListItem> {
    let icons = app.icons();
    let found = &page.found;
    let title = icons.before(Icon::Box, &found.title);
    let mut items = vec![ListItem::text(Span::styled(title, bold()))];
    if !found.description.is_empty() {
        let description = found.description.replace(['\r', '\n'], " ");
        items.push(ListItem::text(description));
    }
    if let Some(downloads) = downloads(app, found) {
        items.push(ListItem::text(Span::styled(downloads, app.colors.dim)));
    }
    items.push(blank());
    let kind = page.addon.kind();
    let mut source = labelled(app, "source", "");
    source
        .spans
        .extend(source_value(app, kind, &entry_name(&page.addon), false).spans);
    items.push(ListItem::text(source));
    match &page.plan {
        None => items.push(field(app, "version", icons.icon(Icon::Busy))),
        Some(Ok(planned)) => items.extend(planned_items(app, planned)),
        Some(Err(error)) => {
            let error = icons.before(Icon::Error, error);
            items.push(ListItem::text(Span::styled(error, app.colors.bad)));
        }
    }
    items.push(blank());
    items.extend(rows(app, page));

    items
}

fn rows(app: &App, page: &ConfirmPage) -> Vec<ListItem> {
    let icons = app.icons();
    let (source, kind) = app
        .add_page()
        .map_or((SourceKind::Modrinth, ProjectKind::Mod), |add| {
            (add.source(), add.kind)
        });
    let mut items = Vec::new();

    for (index, row) in app.confirm_rows().into_iter().enumerate() {
        if row == ConfirmRow::Add {
            items.push(blank());
        }
        items.push(match row {
            ConfirmRow::Into => {
                let folder = kind.install_folder(page.addon.kind());
                let place = app.destination(folder, source.addon_kind());
                let lineage = app.destination_lineage(&place, folder);

                let path = Line::from(path_text(app, &lineage, folder));

                ListItem::choice(index, labelled(app, "into", ""))
                    .with_field_after_the_title(path, Some(Icon::Next))
            }
            ConfirmRow::Side => {
                let side = app
                    .side_to_add()
                    .map_or("inherit", |side| side.name())
                    .to_owned();

                ListItem::choice(index, labelled(app, "side", ""))
                    .with_field_after_the_title(side, Some(Icon::Opened))
            }
            ConfirmRow::Add => {
                let add = if page.adds_when_planned {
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

pub fn draw(frame: &mut Frame, body: Rect, app: &mut App) {
    let Page::Confirm(page) = app.page() else {
        return;
    };
    let (items, selected) = (items(app, page), page.selected);

    list::draw(frame, body, app, items, list::At::Selected(selected));
}

pub fn destinations(frame: &mut Frame, body: Rect, app: &mut App) {
    let Page::Destination { selected, moving } = app.page() else {
        return;
    };
    let selected = *selected;
    let icons = app.icons();
    let shown = match moving {
        Some(id) => app.folder_holding(id),
        None => app.destination_shown(),
    };
    let items = app
        .destinations(moving.as_ref())
        .into_iter()
        .enumerate()
        .map(|(index, lineage)| {
            let label = if lineage.is_empty() {
                after_icon(app, Icon::Pack, &format!("{}/", app.header.name))
            } else {
                path_text(app, &lineage, "")
            };
            let item = ListItem::choice(index, Line::from(label));

            if lineage.last().map(|entry| entry.id.clone()) == shown {
                item.with_value(Span::styled(icons.icon(Icon::Chosen), app.colors.accent))
            } else {
                item
            }
        })
        .collect();

    list::draw(frame, body, app, items, list::At::Selected(selected));
}
