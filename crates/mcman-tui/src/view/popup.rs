use ratatui::{
    layout::Rect,
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Clear},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{app::App, hits::Target, icons::IconSet, view::column};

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

    pub fn width_within(&self, at_most: u16) -> u16 {
        match self.width() <= at_most {
            true => self.width(),
            false => self.width_without_notes(),
        }
    }

    pub fn draw(
        &self,
        frame: &mut Frame,
        place: Rect,
        app: &mut App,
        rows: Vec<MenuRow>,
        selected: Option<usize>,
    ) {
        let has_room_for_notes = self.note > 0 && place.width >= self.width();
        let lines = rows
            .into_iter()
            .map(|row| self.line(row, has_room_for_notes))
            .collect();
        let inner = bordered(frame, place, app);

        list(frame, inner, app, lines, selected);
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
    let heights = vec![1; lines.len()];
    let places = column::places(inner, &heights, selected.unwrap_or(0));
    for (index, (line, row)) in lines.into_iter().zip(places).enumerate() {
        let Some(row) = row else {
            continue;
        };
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
