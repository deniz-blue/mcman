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
        bold,
        list::{self, blank, Item},
        pages::side_name,
        results::{downloads, icon_of, kind_icon},
    },
};

fn folder_name(app: &App, entry: &Entry) -> String {
    let icons = app.icons();
    let name = match entry.name.as_str() {
        "." => "./".to_owned(),
        name => format!("{}/", name.trim_start_matches("./").trim_end_matches('/')),
    };
    let label = match (entry.kind, icons) {
        (EntryKind::Group, IconSet::Plain) => format!("group {}", entry.name),
        (EntryKind::Group, _) => icons.before(Icon::Group, &entry.name),
        (_, IconSet::Plain) => name,
        _ => icons.before(Icon::FolderOpen, &name),
    };

    match entry.side.own {
        Some(side) => format!("{label} {}", side_name(app, side)),
        None => label,
    }
}

fn path_text(app: &App, lineage: &[&Entry], folder: &str) -> String {
    let icons = app.icons();
    let parts: Vec<String> = lineage
        .iter()
        .map(|entry| folder_name(app, entry))
        .collect();

    match (parts.is_empty(), folder) {
        (false, _) => parts.join(&format!(" {} ", icons.icon(Icon::Next))),
        (true, "") => icons.before(Icon::GameFolder, "game folder"),
        (true, folder) => icons.before(Icon::FolderOpen, &format!("{folder}/")),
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

fn planned_items(app: &App, kind: ProjectKind, addition: &Addition) -> Vec<Item> {
    let icons = app.icons();
    let version = addition
        .addons
        .first()
        .and_then(|addon| addon.version.clone())
        .unwrap_or_else(|| "newest".to_owned());
    let mut items = vec![field(app, "version", version)];
    let mut label = "with";

    for addon in addition.addons.iter().skip(1) {
        let icon = match addon.folder {
            folder if folder == kind.folder() => kind_icon(kind),
            _ => Icon::Jar,
        };
        let name = match icons.has_pictures() {
            true => icons.before(icon, &addon.title),
            false => addon.title.clone(),
        };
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
    let kind = app.add_page().map_or(ProjectKind::Mod, |add| add.kind);
    let found = &page.found;
    let title = match icons.has_pictures() {
        true => icons.before(icon_of(kind, found), &found.title),
        false => found.title.clone(),
    };
    let mut items = vec![Item::text(Span::styled(title, bold()))];
    if !found.description.is_empty() {
        let description = found.description.replace(['\r', '\n'], " ");
        items.push(Item::text(description));
    }
    if let Some(downloads) = downloads(app, found) {
        items.push(Item::text(Span::styled(downloads, app.colors.dim)));
    }
    items.push(blank());
    match &page.plan {
        None => items.push(field(app, "version", icons.icon(Icon::Busy))),
        Some(Ok(addition)) => items.extend(planned_items(app, kind, addition)),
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

                Item::choice(
                    index,
                    labelled(app, "into", opens(path_text(app, &lineage, folder))),
                )
            }
            ConfirmRow::Side => {
                let side = app
                    .side_to_add()
                    .map_or("inherit".to_owned(), |side| side_name(app, side));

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
    let Page::Destination { selected } = *app.page() else {
        return;
    };
    let icons = app.icons();
    let shown = app.destination_shown();
    let items = app
        .destinations()
        .into_iter()
        .enumerate()
        .map(|(index, lineage)| {
            let label = match lineage.is_empty() {
                true => icons.before(Icon::Pack, &format!("{}/", app.header.name)),
                false => path_text(app, &lineage, ""),
            };
            let item = Item::choice(index, label);

            match lineage.last().map(|entry| entry.id.clone()) == shown {
                true => item.with_value(Span::styled(icons.icon(Icon::Chosen), app.colors.accent)),
                false => item,
            }
        })
        .collect();

    list::draw(frame, body, app, items, selected);
}
