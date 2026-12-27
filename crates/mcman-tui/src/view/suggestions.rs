use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::{App, Folder},
    icons::Icon,
    view::{
        popup::{self, MenuColumns, MenuRow},
        tinted,
    },
};

const SEPARATOR: &str = "/";
const MOST_SHOWN: usize = 10;

fn row(app: &App, folder: &Folder, typed: &str) -> MenuRow {
    let icons = app.icons();
    let icon = match icons.has_pictures() {
        true => Span::styled(
            icons.icon(Icon::FolderClosed),
            tinted(app, Icon::FolderClosed),
        ),
        false => Span::default(),
    };
    let lower = folder.path.to_ascii_lowercase();
    let found = lower.find(&typed.to_ascii_lowercase()).unwrap_or_default();
    let (before, rest) = folder.path.split_at(found);
    let (matched, after) = rest.split_at(typed.len().min(rest.len()));

    MenuRow {
        icons: vec![icon],
        label: Line::from(vec![
            Span::raw(before.to_owned()),
            Span::styled(matched.to_owned(), Modifier::BOLD),
            Span::raw(format!("{after}{SEPARATOR}")),
        ]),
        note: Span::styled(folder.words, app.colors.dim),
    }
}

fn columns(app: &App, folders: &[Folder]) -> MenuColumns {
    let unmatched: Vec<MenuRow> = folders.iter().map(|folder| row(app, folder, "")).collect();

    MenuColumns::fitting(&unmatched)
}

pub fn place(app: &App, area: Rect, named_row: Rect, indent: u16) -> Rect {
    let Some(naming) = app.naming() else {
        return Rect::default();
    };
    let width = columns(app, &naming.folders).width();
    let shown = naming.suggestions().len().min(MOST_SHOWN);
    let at_most = naming.folders.len().min(MOST_SHOWN);

    popup::place(area, named_row, indent, width, shown, at_most)
}

pub fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    let Some(naming) = app.naming() else {
        return;
    };
    let columns = columns(app, &naming.folders);
    let typed = naming.input.value().trim();
    let selected = naming.highlighted();
    let rows = naming
        .suggestions()
        .into_iter()
        .map(|folder| row(app, folder, typed))
        .collect();

    columns.draw(frame, place, app, rows, selected);
}
