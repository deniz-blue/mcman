use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::{App, Page, PickOption},
    hits::ClickTarget,
    icons::Icon,
    view::{
        after_icons,
        popup::{self, Anchor, Menu, MenuColumns, MenuRow},
        tinted,
        tree_layout::indent_under_the_name,
    },
};

fn rows(app: &App, options: &[PickOption], current: Option<usize>) -> Vec<MenuRow> {
    let icons = app.icons();

    options
        .iter()
        .enumerate()
        .map(|(index, option)| {
            let mark = if current == Some(index) {
                icons.icon(Icon::Chosen)
            } else {
                ""
            };
            let logos = option.logos.iter().copied();
            let logos = logos.filter(|_| icons.has_pictures());

            MenuRow {
                icons: vec![Span::styled(mark, tinted(app, Icon::Chosen))],
                label: Line::from(after_icons(app, logos, &option.label)),
                note: Span::styled(option.note.clone(), app.colors.dim),
            }
        })
        .collect()
}

fn anchor(app: &App, area: Rect) -> Anchor {
    let target = match app.page() {
        Page::Tree => Some(ClickTarget::Row(app.cursor)),
        Page::Entry(page) => Some(ClickTarget::Item(page.selected)),
        Page::Confirm(confirm) => Some(ClickTarget::Item(confirm.selected)),
        _ => None,
    };
    let row = target.and_then(|target| app.hits.area_of(&target));
    let Some(row) = row else {
        let row = Rect { height: 0, ..area };
        return Anchor { row, indent: 0 };
    };
    let indent = match app.page() {
        Page::Tree => indent_under_the_name(app),
        _ => row.x.saturating_sub(area.x),
    };

    Anchor { row, indent }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(menu) = &app.value_menu else {
        return;
    };
    let rows = rows(app, &menu.options, menu.current);
    let columns = MenuColumns::fitting(&rows);
    let width = columns.width_within(area.width);
    let count = menu.options.len();
    let place = popup::place(area, anchor(app, area), width, count, count);
    Menu {
        columns,
        rows,
        selected: Some(menu.selected),
    }
    .draw(frame, place, app);
}
