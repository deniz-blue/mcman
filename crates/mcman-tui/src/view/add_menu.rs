use mcman_edit::kdl::node_meaning;
use ratatui::{layout::Rect, text::Line, Frame};

use crate::{
    app::App,
    view::{
        after_icon,
        list::{self, Item},
    },
};

const MOST_ROWS_OF_MEANING: usize = 3;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(menu) = app.add_menu() else {
        return;
    };
    let icons = app.icons();
    let items = menu
        .kinds
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            let label = match icons.has_pictures() {
                true => Line::from(after_icon(app, kind.icon, kind.label)),
                false => Line::raw(kind.label),
            };
            let meaning = node_meaning(kind.node).unwrap_or_default();
            let meaning = Line::styled(meaning, app.colors.dim);

            Item::choice(index, label).with_below(meaning, MOST_ROWS_OF_MEANING)
        })
        .collect();
    let selected = menu.selected;

    list::draw(frame, area, app, items, selected);
}
