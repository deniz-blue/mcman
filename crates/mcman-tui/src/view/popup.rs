use ratatui::{
    layout::Rect,
    style::Style,
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Clear},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{app::App, hits::ClickTarget, icons::IconSet, view::column};

pub const BORDERS: u16 = 2;

const EDGE: usize = 1;
const GAP: usize = 3;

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

#[derive(Clone, Copy)]
pub struct Anchor {
    pub row: Rect,
    pub indent: u16,
}

pub fn place(area: Rect, anchor: Anchor, width: u16, rows: usize, rows_at_most: usize) -> Rect {
    let Anchor { row, indent } = anchor;
    let tall = |rows: usize| u16::try_from(rows).unwrap_or(u16::MAX - BORDERS) + BORDERS;
    let rows_below = area.bottom().saturating_sub(row.bottom());
    let rows_above = row.y.saturating_sub(area.y);
    let tallest = tall(rows_at_most);
    let is_below = tallest <= rows_below || tallest > rows_above && rows_below >= rows_above;
    let room = if is_below { rows_below } else { rows_above };
    let height = tall(rows).min(room).max(BORDERS + 1).min(area.height);
    let y = if is_below {
        row.bottom().min(area.bottom() - height)
    } else {
        row.y.saturating_sub(height).max(area.y)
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

pub struct MenuRow {
    pub icons: Vec<Span<'static>>,
    pub label: Line<'static>,
    pub note: Span<'static>,
}

pub struct MenuColumns {
    icons: Vec<usize>,
    label: usize,
    note: usize,
}

impl MenuColumns {
    pub fn fitting(rows: &[MenuRow]) -> Self {
        let widest = |of: &dyn Fn(&MenuRow) -> usize| rows.iter().map(of).max().unwrap_or(0);
        let icons = (0..rows.first().map_or(0, |row| row.icons.len()))
            .map(|column| match widest(&|row| row.icons[column].width()) {
                0 => 0,
                width => width + 1,
            })
            .collect();

        Self {
            icons,
            label: widest(&|row| row.label.width()),
            note: widest(&|row| row.note.width()),
        }
    }

    fn width_without_notes(&self) -> u16 {
        let across = EDGE + self.icons.iter().sum::<usize>() + self.label + EDGE;

        u16::try_from(across).map_or(u16::MAX, |across| across.saturating_add(BORDERS))
    }

    pub fn width(&self) -> u16 {
        let notes = match self.note {
            0 => 0,
            note => u16::try_from(GAP + note).unwrap_or(u16::MAX),
        };

        self.width_without_notes().saturating_add(notes)
    }

    fn width_within(&self, at_most: u16) -> u16 {
        if self.width() <= at_most {
            self.width()
        } else {
            self.width_without_notes()
        }
    }

    fn line(&self, row: MenuRow, with_note: bool) -> Line<'static> {
        let mut spans = vec![Span::raw(" ".repeat(EDGE))];
        for (icon, column) in row.icons.into_iter().zip(&self.icons) {
            if *column > 0 {
                let pad = column.saturating_sub(icon.width());
                spans.push(icon);
                spans.push(Span::raw(" ".repeat(pad)));
            }
        }
        let gap = self.label.saturating_sub(row.label.width()) + GAP;
        spans.extend(row.label.spans);
        if with_note {
            spans.push(Span::raw(" ".repeat(gap)));
            spans.push(row.note);
        }

        Line::from(spans)
    }
}

pub struct Menu {
    pub columns: MenuColumns,
    pub rows: Vec<MenuRow>,
    pub selected: Option<usize>,
}

impl Menu {
    pub fn fitting(rows: Vec<MenuRow>, selected: Option<usize>) -> Self {
        Self {
            columns: MenuColumns::fitting(&rows),
            rows,
            selected,
        }
    }

    pub fn place(&self, area: Rect, anchor: Anchor) -> Rect {
        let width = self.columns.width_within(area.width);
        let count = self.rows.len();

        place(area, anchor, width, count, count)
    }

    pub fn draw(self, frame: &mut Frame, place: Rect, app: &mut App) {
        let has_room_for_notes = self.columns.note > 0 && place.width >= self.columns.width();
        let lines = self
            .rows
            .into_iter()
            .map(|row| self.columns.line(row, has_room_for_notes))
            .collect();
        let inner = bordered(frame, place, app);

        list(frame, inner, app, lines, self.selected);
    }
}

pub fn bordered(frame: &mut Frame, place: Rect, app: &mut App) -> Rect {
    let set = match app.ui.icons() {
        IconSet::Plain => ASCII_BORDER,
        _ => border::PLAIN,
    };
    let block = Block::bordered()
        .border_set(set)
        .border_style(app.ui.colors.dim)
        .style(app.ui.colors.raised);
    let inner = block.inner(place);

    end_the_wide_characters_left_of(frame, place);
    frame.render_widget(Clear, place);
    frame.render_widget(block, place);
    app.ui.drawn.hits.add(place, ClickTarget::Popup);

    inner
}

pub fn list(
    frame: &mut Frame,
    inner: Rect,
    app: &mut App,
    lines: Vec<Line>,
    selected: Option<usize>,
) {
    let heights = vec![1; lines.len()];
    let places = column::places(inner, &heights, selected.unwrap_or(0));
    for (index, (line, row)) in lines.into_iter().zip(places).enumerate() {
        let Some(row) = row else {
            continue;
        };
        let hovered = app.ui.mouse.at.is_some_and(|pointer| row.contains(pointer));
        let style = match (selected == Some(index), hovered) {
            (true, _) => app.ui.colors.selected,
            (_, true) => app.ui.colors.hover,
            _ => Style::default(),
        };
        app.ui.drawn.hits.add(row, ClickTarget::MenuItem(index));
        frame.render_widget(line.style(style), row);
    }
}
