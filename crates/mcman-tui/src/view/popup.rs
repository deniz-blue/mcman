use ratatui::{
    layout::Rect,
    symbols::border,
    text::Line,
    widgets::{Block, Clear},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{app::App, hits::Target, icons::IconSet};

pub const BORDERS: u16 = 2;

const ASCII_BORDER: border::Set<'static> = border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};

pub fn place(
    area: Rect,
    anchor: Rect,
    indent: u16,
    width: u16,
    rows: usize,
    rows_at_most: usize,
) -> Rect {
    let tall = |rows: usize| u16::try_from(rows).unwrap_or(u16::MAX - BORDERS) + BORDERS;
    let rows_below = area.bottom().saturating_sub(anchor.bottom());
    let rows_above = anchor.y.saturating_sub(area.y);
    let tallest = tall(rows_at_most);
    let is_below = tallest <= rows_below || tallest > rows_above && rows_below >= rows_above;
    let room = match is_below {
        true => rows_below,
        false => rows_above,
    };
    let height = tall(rows).min(room).max(BORDERS + 1).min(area.height);
    let y = match is_below {
        true => anchor.bottom().min(area.bottom() - height),
        false => anchor.y.saturating_sub(height).max(area.y),
    };
    let width = width.min(area.width);

    Rect {
        x: (area.x + indent).min(area.right() - width),
        y,
        width,
        height,
    }
}

fn end_the_wide_characters_left_of(frame: &mut Frame, place: Rect) {
    let Some(left) = place.x.checked_sub(1) else {
        return;
    };
    for y in place.top()..place.bottom() {
        if let Some(cell) = frame.buffer_mut().cell_mut((left, y)) {
            if cell.symbol().width() > 1 {
                cell.set_symbol(" ");
            }
        }
    }
}

pub fn draw(
    frame: &mut Frame,
    place: Rect,
    app: &mut App,
    lines: Vec<Line>,
    selected: Option<usize>,
) {
    let inner = bordered(frame, place, app);
    list(frame, inner, app, lines, selected);
}

pub fn bordered(frame: &mut Frame, place: Rect, app: &mut App) -> Rect {
    let set = match app.icons() {
        IconSet::Plain => ASCII_BORDER,
        _ => border::PLAIN,
    };
    let block = Block::bordered()
        .border_set(set)
        .border_style(app.colors.dim)
        .style(app.colors.raised);
    let inner = block.inner(place);

    end_the_wide_characters_left_of(frame, place);
    frame.render_widget(Clear, place);
    frame.render_widget(block, place);
    app.hits.add(place, Target::Popup);

    inner
}

pub fn list(
    frame: &mut Frame,
    inner: Rect,
    app: &mut App,
    lines: Vec<Line>,
    selected: Option<usize>,
) {
    let past_the_selected = selected.map_or(0, |at| at + 1);
    let first = past_the_selected.saturating_sub(usize::from(inner.height));
    let shown = lines.into_iter().enumerate().skip(first);
    for (y, (index, line)) in (inner.y..inner.bottom()).zip(shown) {
        let row = Rect::new(inner.x, y, inner.width, 1);
        let hovered = app.pointer.is_some_and(|pointer| row.contains(pointer));
        let style = match (selected == Some(index), hovered) {
            (true, _) => app.colors.selected,
            (_, true) => app.colors.hover,
            _ => Default::default(),
        };
        app.hits.add(row, Target::MenuItem(index));
        frame.render_widget(line.style(style), row);
    }
}
