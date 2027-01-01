use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};

use crate::{
    app::App,
    icons::Icon,
    view::{
        controls::underlining,
        popup::{Anchor, Menu, MenuRow},
        tinted,
    },
};

fn menu(app: &App) -> Option<Menu> {
    let add_menu = app.add_menu()?;
    let icons = app.ui.icons();
    let drawn = |icon: Option<Icon>| {
        icon.filter(|_| icons.has_pictures())
            .map_or_else(Span::default, |icon| {
                Span::styled(icons.icon(icon), tinted(&app.ui, icon))
            })
    };
    let rows = add_menu
        .choices
        .iter()
        .map(|choice| MenuRow {
            icons: vec![drawn(Some(choice.icon)), drawn(choice.logo)],
            label: Line::from(underlining(choice.label, choice.letter, Style::new())),
            note: Span::styled(choice.words, app.ui.colors.dim),
        })
        .collect();

    Some(Menu::fitting(rows, Some(add_menu.selected)))
}

pub fn place(app: &App, area: Rect, anchor: Anchor) -> Rect {
    menu(app).map_or_else(Rect::default, |menu| menu.place(area, anchor))
}

pub fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    if let Some(menu) = menu(app) {
        menu.draw(frame, place, app);
    }
}
