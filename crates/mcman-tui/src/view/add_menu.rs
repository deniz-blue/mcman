use ratatui::{
    layout::Rect,
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Clear},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, NewKind},
    hits::Target,
    icons::IconSet,
    view::tinted,
};

const BORDERS: u16 = 2;
const BLANK_ROWS: u16 = 2;
const EDGE: usize = 1;
const GAP: usize = 3;
const LETTER: usize = 1;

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

struct Columns {
    icon: usize,
    name: usize,
    words: usize,
}

impl Columns {
    fn of(app: &App, kinds: &[NewKind]) -> Self {
        let widest = |of: &dyn Fn(&NewKind) -> usize| kinds.iter().map(of).max().unwrap_or(0);
        let icon = match app.icons().has_pictures() {
            true => widest(&|kind| app.icons().icon(kind.icon).width()) + 1,
            false => 0,
        };

        Self {
            icon,
            name: widest(&|kind| kind.label.width()),
            words: widest(&|kind| kind.words.width()),
        }
    }

    fn without_words(&self) -> usize {
        EDGE + self.icon + self.name + GAP + LETTER + EDGE
    }

    fn with_words(&self) -> usize {
        self.without_words() + self.words + GAP
    }

    fn row(&self, app: &App, kind: NewKind, width: usize) -> Line<'static> {
        let mut spans = vec![Span::raw(" ".repeat(EDGE))];
        if self.icon > 0 {
            let icon = app.icons().icon(kind.icon);
            spans.push(Span::styled(icon, tinted(app, kind.icon)));
            spans.push(Span::raw(" ".repeat(self.icon - icon.width())));
        }
        spans.push(Span::raw(format!("{:<1$}", kind.label, self.name)));
        if width >= self.with_words() {
            spans.push(Span::raw(" ".repeat(GAP)));
            spans.push(Span::styled(kind.words, app.colors.dim));
        }
        let used: usize = spans.iter().map(Span::width).sum();
        let before_the_letter = width.saturating_sub(used + LETTER + EDGE);
        spans.push(Span::raw(" ".repeat(before_the_letter)));
        spans.push(Span::styled(kind.letter.to_string(), app.colors.dim));

        Line::from(spans)
    }
}

pub fn place(app: &App, area: Rect, selected_row: Rect, indent: u16) -> Rect {
    let Some(menu) = app.add_menu() else {
        return Rect::default();
    };
    let columns = Columns::of(app, &menu.kinds);
    let across = |columns: usize| u16::try_from(columns).unwrap_or(u16::MAX) + BORDERS;
    let width = match across(columns.with_words()) <= area.width {
        true => across(columns.with_words()),
        false => across(columns.without_words()).min(area.width),
    };
    let rows_below = area.bottom().saturating_sub(selected_row.bottom());
    let rows_above = selected_row.y.saturating_sub(area.y);
    let bordered = menu.kinds.len() as u16 + BORDERS;
    let airy = bordered + BLANK_ROWS;
    let height = match airy <= rows_below.max(rows_above) {
        true => airy,
        false => bordered.min(area.height),
    };
    let y = if height <= rows_below {
        selected_row.bottom()
    } else if height <= rows_above {
        selected_row.y - height
    } else {
        area.bottom() - height
    };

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

pub fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    let Some(menu) = app.add_menu() else {
        return;
    };
    let (kinds, selected) = (menu.kinds.clone(), menu.selected);
    let columns = Columns::of(app, &kinds);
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

    let count = kinds.len() as u16;
    let blank_above = u16::from(inner.height >= count + BLANK_ROWS);
    let first = (selected as u16 + 1).saturating_sub(inner.height);
    for (index, kind) in (0..).zip(kinds).skip(usize::from(first)) {
        let y = inner.y + blank_above + index - first;
        if y >= inner.bottom() {
            break;
        }
        let row = Rect::new(inner.x, y, inner.width, 1);
        let line = columns.row(app, kind, usize::from(row.width));
        let index = usize::from(index);
        let hovered = app.pointer.is_some_and(|pointer| row.contains(pointer));
        let style = match (index == selected, hovered) {
            (true, _) => app.colors.selected,
            (_, true) => app.colors.hover,
            _ => Default::default(),
        };
        app.hits.add(row, Target::MenuItem(index));
        frame.render_widget(line.style(style), row);
    }
}
