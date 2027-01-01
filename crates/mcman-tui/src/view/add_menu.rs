use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::{App, MenuChoice},
    icons::Icon,
    view::{
        controls::underlining,
        popup::{self, Anchor, Menu, MenuColumns, MenuRow},
        tinted,
    },
};

fn rows(app: &App, choices: &[MenuChoice]) -> Vec<MenuRow> {
    let icons = app.ui.icons();
    let drawn = |icon: Option<Icon>| {
        icon.filter(|_| icons.has_pictures())
            .map_or_else(Span::default, |icon| {
                Span::styled(icons.icon(icon), tinted(&app.ui, icon))
            })
    };

    choices
        .iter()
        .map(|choice| MenuRow {
            icons: vec![drawn(Some(choice.icon)), drawn(choice.logo)],
            label: Line::from(underlining(choice.label, choice.letter, Style::new())),
            note: Span::styled(choice.words, app.ui.colors.dim),
        })
        .collect()
}

pub fn place(app: &App, area: Rect, anchor: Anchor) -> Rect {
    let Some(menu) = app.add_menu() else {
        return Rect::default();
    };
    let width = MenuColumns::fitting(&rows(app, &menu.choices)).width_within(area.width);
    let count = menu.choices.len();

    popup::place(area, anchor, width, count, count)
}

pub fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    let Some(menu) = app.add_menu() else {
        return;
    };
    let rows = rows(app, &menu.choices);
    let selected = menu.selected;

    Menu {
        columns: MenuColumns::fitting(&rows),
        rows,
        selected: Some(selected),
    }
    .draw(frame, place, app);
}
