use mcman_edit::kdl::node_meaning;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    view::list::{self, Item},
};

const BETWEEN_COLUMNS: usize = 3;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(menu) = app.add_menu() else {
        return;
    };
    let icons = app.icons();
    let labels = menu.kinds.iter().map(|kind| kind.label.width()).max();
    let column = labels.unwrap_or(0) + BETWEEN_COLUMNS;
    let items = menu
        .kinds
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            let label = match icons.has_pictures() {
                true => icons.before(kind.icon, kind.label),
                false => kind.label.to_owned(),
            };
            let gap = " ".repeat(column.saturating_sub(kind.label.width()));
            let meaning = node_meaning(kind.node).unwrap_or_default();
            let meaning = Span::styled(meaning, app.colors.dim);
            let line = Line::from(vec![Span::raw(label), Span::raw(gap), meaning]);

            Item::choice(index, line)
        })
        .collect();
    let selected = menu.selected;

    list::draw(frame, area, app, items, selected);
}
