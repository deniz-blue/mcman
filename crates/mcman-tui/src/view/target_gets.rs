use ratatui::{layout::Rect, text::Line, Frame};

use crate::{
    app::App,
    view::{
        after_icon,
        list::{self, Item},
        tree::icon_and_name,
    },
};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some((target, selected)) = app.shown_target_gets() else {
        return;
    };
    let items = app
        .entries_in_target(&target)
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let from = Line::styled(app.where_from(&entry.id), app.colors.dim);

            let (icon, name) = icon_and_name(app, entry);
            let title = Line::from(after_icon(app, icon, &name));

            Item::choice(index, title).with_value(from)
        })
        .collect();

    list::draw(frame, area, app, items, selected);
}
