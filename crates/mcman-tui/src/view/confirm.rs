use mcman_edit::{Entry, EntryKind};
use mcman_ops::editing::{Addition, ProjectKind, SourceKind};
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
        list::{self, blank, Item},
        results::downloads,
        tree::source_value,
    },
};

fn folder_name(app: &App, entry: &Entry) -> Vec<Span<'static>> {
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
        .map(|entry| folder_name(app, entry))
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

fn field(app: &App, label: &str, value: impl Into<Span<'static>>) -> Item {
    Item::text(labelled(app, label, value))
}

fn planned_items(app: &App, addition: &Addition) -> Vec<Item> {
    let icons = app.icons();
    let version = addition
        .addons
        .first()
        .and_then(|addon| addon.version.clone())
        .map(Span::raw)
        .unwrap_or_else(|| Span::styled("newest", app.colors.dim));
    let mut items = vec![field(app, "version", version)];
    let mut label = "with";

    for addon in addition.addons.iter().skip(1) {
        let name = icons.before(Icon::Box, &addon.title);
        items.push(field(app, label, name));
        label = "";
    }
    if !addition.unavailable.is_empty() {
        let missing = format!("no version of {}", addition.unavailable.join(", "));
        let missing = icons.before(Icon::Error, &missing);
        items.push(Item::text(Span::styled(missing, app.colors.bad)));
    }

    items
}

fn items(app: &App, page: &ConfirmPage) -> Vec<Item> {
    let icons = app.icons();
    let found = &page.found;
    let title = icons.before(Icon::Box, &found.title);
    let mut items = vec![Item::text(Span::styled(title, bold()))];
    if !found.description.is_empty() {
        let description = found.description.replace(['\r', '\n'], " ");
        items.push(Item::text(description));
    }
    if let Some(downloads) = downloads(app, found) {
        items.push(Item::text(Span::styled(downloads, app.colors.dim)));
    }
    items.push(blank());
    let kind = page.candidate.source_kind().addon_kind();
    let mut source = labelled(app, "source", "");
    source
        .spans
        .extend(source_value(app, kind, &page.candidate.entry_name(), false).spans);
    items.push(Item::text(source));
    match &page.plan {
        None => items.push(field(app, "version", icons.icon(Icon::Busy))),
        Some(Ok(addition)) => items.extend(planned_items(app, addition)),
        Some(Err(error)) => {
            let error = icons.before(Icon::Error, error);
            items.push(Item::text(Span::styled(error, app.colors.bad)));
        }
    }
    items.push(blank());
    items.extend(rows(app, page));

    items
}

fn rows(app: &App, page: &ConfirmPage) -> Vec<Item> {
    let icons = app.icons();
    let (source, kind) = app
        .add_page()
        .map_or((SourceKind::Modrinth, ProjectKind::Mod), |add| {
            (add.source(), add.kind)
        });
    let opens = |value: String| format!("{value} {}", icons.icon(Icon::Next));
    let mut items = Vec::new();

    for (index, row) in app.confirm_rows().into_iter().enumerate() {
        items.push(match row {
            ConfirmRow::Into => {
                let folder = page.candidate.install_folder(kind);
                let place = app.destination(folder, source);
                let lineage = app.destination_lineage(&place, folder);

                let mut into = labelled(app, "into", "");
                into.spans.extend(path_text(app, &lineage, folder));
                into.push_span(Span::raw(format!(" {}", icons.icon(Icon::Next))));

                Item::choice(index, into)
            }
            ConfirmRow::Side => {
                let side = app
                    .side_to_add()
                    .map_or("inherit", |side| side.name())
                    .to_owned();

                Item::choice(index, labelled(app, "side", opens(side)))
            }
            ConfirmRow::Add => {
                let add = match icons {
                    IconSet::Plain => "[ add ]".to_owned(),
                    _ => icons.before(Icon::Add, "add"),
                };
                let add = match page.adds_when_planned {
                    true => format!("{add} {}", icons.icon(Icon::Busy)),
                    false => add,
                };

                Item::choice(index, Span::styled(add, app.colors.accent))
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

    list::draw(frame, body, app, items, selected);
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
            let label = match lineage.is_empty() {
                true => after_icon(app, Icon::Pack, &format!("{}/", app.header.name)),
                false => path_text(app, &lineage, ""),
            };
            let item = Item::choice(index, Line::from(label));

            match lineage.last().map(|entry| entry.id.clone()) == shown {
                true => item.with_value(Span::styled(icons.icon(Icon::Chosen), app.colors.accent)),
                false => item,
            }
        })
        .collect();

    list::draw(frame, body, app, items, selected);
}
