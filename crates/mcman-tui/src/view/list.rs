use ratatui::{
    buffer::Buffer,
    layout::Rect,
    text::Line,
    widgets::{Paragraph, StatefulWidget, Widget, Wrap},
};
use unicode_truncate::UnicodeTruncateStr;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::ui::Ui,
    hits::ClickTarget,
    view::{column, controls::BoxedValue},
};

pub(crate) mod button_row;
pub(crate) mod label_row;
pub(crate) mod result_row;
pub(crate) mod text_row;

const PADDING: u16 = 1;
const INDENT: u16 = 4;
const WIDEST: u16 = 100;

pub(crate) struct RowPlace {
    pub area: Rect,
    pub field_width: u16,
    pub is_selected: bool,
}

pub(crate) trait ListRow {
    fn height(&self, width: u16, field_width: u16) -> u16;

    fn render(self: Box<Self>, place: RowPlace, buf: &mut Buffer, ui: &mut Ui);

    fn index(&self) -> Option<usize> {
        None
    }

    fn takes_the_highlight(&self) -> bool {
        true
    }

    fn shows_whole_or_not_at_all(&self) -> bool {
        false
    }

    fn field_value_width(&self) -> usize {
        0
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ListPosition {
    Selected(usize),
    ScrolledTo(usize),
}

impl ListPosition {
    fn index(self) -> usize {
        match self {
            Self::Selected(index) | Self::ScrolledTo(index) => index,
        }
    }

    fn selected(self) -> Option<usize> {
        match self {
            Self::Selected(index) => Some(index),
            Self::ScrolledTo(_) => None,
        }
    }
}

pub(crate) struct ItemList {
    rows: Vec<Box<dyn ListRow>>,
    position: ListPosition,
}

impl Default for ItemList {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            position: ListPosition::ScrolledTo(0),
        }
    }
}

impl ItemList {
    pub(crate) fn push(&mut self, row: impl ListRow + 'static) {
        self.rows.push(Box::new(row));
    }

    pub(crate) fn at(mut self, position: ListPosition) -> Self {
        self.position = position;
        self
    }
}

impl<Row: ListRow + 'static> FromIterator<Row> for ItemList {
    fn from_iter<Rows: IntoIterator<Item = Row>>(rows: Rows) -> Self {
        let mut list = Self::default();
        for row in rows {
            list.push(row);
        }

        list
    }
}

impl StatefulWidget for ItemList {
    type State = Ui;

    fn render(self, area: Rect, buf: &mut Buffer, ui: &mut Ui) {
        let area = Rect {
            width: area.width.min(WIDEST),
            ..area
        };
        let widest_value = self.rows.iter().map(|row| row.field_value_width()).max();
        let room = area.width.saturating_sub(INDENT + PADDING);
        let field_width = BoxedValue::width_for(widest_value.unwrap_or(0), room);
        let heights: Vec<u16> = self
            .rows
            .iter()
            .map(|row| row.height(area.width, field_width))
            .collect();
        let scrolled_to = Some(self.position.index());
        let shown = self.rows.iter().position(|row| row.index() == scrolled_to);
        let places = column::places(area, &heights, shown.unwrap_or(0));

        for ((row, &height), place) in self.rows.into_iter().zip(&heights).zip(places) {
            let Some(place) = place else {
                continue;
            };
            let is_cut_off = place.height < height && place.y > area.y;
            if is_cut_off && row.shows_whole_or_not_at_all() {
                continue;
            }
            let is_selected = row.index().is_some() && row.index() == self.position.selected();
            if let Some(index) = row.index() {
                if row.takes_the_highlight() {
                    highlight(place, is_selected, buf, ui);
                }
                ui.drawn.hits.add(place, ClickTarget::Item(index));
            }
            let place = RowPlace {
                area: place,
                field_width,
                is_selected,
            };
            row.render(place, buf, ui);
        }
    }
}

fn highlight(area: Rect, is_selected: bool, buf: &mut Buffer, ui: &Ui) {
    let is_hovered = ui.mouse.at.is_some_and(|pointer| area.contains(pointer));
    let style = match (is_selected, is_hovered) {
        (true, _) => ui.colors.selected,
        (false, true) => ui.colors.hover,
        (false, false) => return,
    };
    buf.set_style(area, style);
}

fn wrapped(words: Line<'static>) -> Paragraph<'static> {
    Paragraph::new(words).wrap(Wrap { trim: false })
}

fn rows_taken(words: &Paragraph, width: u16) -> u16 {
    words.line_count(width).max(1) as u16
}

fn width_inside_the_padding(width: u16) -> u16 {
    width.saturating_sub(PADDING * 2)
}

fn cut_to_width(mut line: Line<'static>, width: u16) -> Line<'static> {
    let excess = line.width().saturating_sub(width.into());
    if let Some(first) = line.spans.first_mut().filter(|_| excess > 0) {
        let room = first.content.width().saturating_sub(excess + 1);
        let (kept, _) = first.content.unicode_truncate(room);
        first.content = format!("{}…", kept.trim_end()).into();
    }

    line
}

pub(crate) struct ValueWords {
    pub words: Line<'static>,
    pub on_click: Option<ClickTarget>,
}

impl ValueWords {
    fn columns(&self, most: u16) -> u16 {
        (self.words.width() as u16).min(most)
    }

    fn render(self, area: Rect, buf: &mut Buffer, ui: &mut Ui) {
        if let Some(target) = self.on_click {
            ui.drawn.hits.add(area, target);
        }
        self.words.render(area, buf);
    }
}
