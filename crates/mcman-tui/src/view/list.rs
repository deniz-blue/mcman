use ratatui::{
    layout::{Rect, Size},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{app::App, hits::Target, view::thumbnail::Thumbnail};

const PADDING: u16 = 1;
const INDENT: u16 = 4;
const WIDEST: u16 = 100;

pub struct Item {
    title: Line<'static>,
    value: Line<'static>,
    below: Option<(Line<'static>, usize)>,
    index: Option<usize>,
    on_value: Option<Target>,
    thumbnail: Option<Thumbnail>,
}

impl Item {
    pub fn text(title: impl Into<Line<'static>>) -> Self {
        Self {
            title: title.into(),
            value: Line::default(),
            below: None,
            index: None,
            on_value: None,
            thumbnail: None,
        }
    }

    pub fn choice(index: usize, title: impl Into<Line<'static>>) -> Self {
        Self {
            index: Some(index),
            ..Self::text(title)
        }
    }

    pub fn with_value(mut self, value: impl Into<Line<'static>>) -> Self {
        self.value = value.into();
        self
    }

    pub fn with_button(mut self, value: impl Into<Line<'static>>, target: Target) -> Self {
        self.on_value = Some(target);
        self.with_value(value)
    }

    pub fn with_thumbnail(mut self, thumbnail: Thumbnail) -> Self {
        self.thumbnail = Some(thumbnail);
        self
    }

    pub fn with_below(mut self, below: impl Into<Line<'static>>, most_rows: usize) -> Self {
        self.below = Some((below.into(), most_rows));
        self
    }
}

struct Measured {
    item: Item,
    title: Paragraph<'static>,
    title_rows: u16,
    value_is_beside: bool,
    below: Option<(Paragraph<'static>, u16)>,
}

impl Measured {
    fn new(item: Item, width: u16) -> Self {
        let value_width = item.value.width();
        let text_width = width.saturating_sub(PADDING * 2);
        let has_thumbnail = item.thumbnail.is_some();
        let value_is_beside = has_thumbnail
            || value_width == 0
            || item.title.width() + value_width + 2 <= usize::from(text_width);
        let title = Paragraph::new(item.title.clone()).wrap(Wrap { trim: false });
        let title_rows = match has_thumbnail {
            true => 1,
            false => title.line_count(text_width).max(1) as u16,
        };
        let below = item.below.as_ref().map(|(line, most)| {
            let below = Paragraph::new(line.clone()).wrap(Wrap { trim: true });
            let rows = below
                .line_count(width.saturating_sub(INDENT + 1))
                .min(*most);

            (below, rows as u16)
        });

        Self {
            item,
            title,
            title_rows,
            value_is_beside,
            below,
        }
    }

    fn rows(&self) -> u16 {
        if self.item.thumbnail.is_some() {
            return Thumbnail::SIZE.height;
        }
        let below = self.below.as_ref().map_or(0, |(_, rows)| *rows);

        self.title_rows + u16::from(!self.value_is_beside) + below
    }
}

fn first_shown(items: &[Measured], selected: usize, height: u16) -> usize {
    let Some(at) = items
        .iter()
        .position(|sized| sized.item.index == Some(selected))
    else {
        return 0;
    };
    let rows_through = |first: usize| -> u16 { items[first..=at].iter().map(Measured::rows).sum() };
    let mut first = 0;
    while first < at && rows_through(first) > height {
        first += 1;
    }

    first
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App, items: Vec<Item>, selected: usize) {
    draw_rows(frame, area, app, items, selected, true);
}

pub fn draw_unmarked(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    items: Vec<Item>,
    scrolled_to: usize,
) {
    draw_rows(frame, area, app, items, scrolled_to, false);
}

fn draw_rows(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    items: Vec<Item>,
    selected: usize,
    is_marked: bool,
) {
    let area = Rect {
        width: area.width.min(WIDEST),
        ..area
    };
    let items: Vec<Measured> = items
        .into_iter()
        .map(|item| Measured::new(item, area.width))
        .collect();
    let first = first_shown(&items, selected, area.height);
    let mut y = area.y;

    for sized in items.into_iter().skip(first) {
        let row = Rect {
            y,
            height: sized.rows(),
            ..area
        }
        .intersection(area);
        if row.height == 0 {
            break;
        }
        y += row.height;
        let marked = is_marked.then_some(selected);
        draw_one(frame, row, app, sized, marked);
    }
}

fn draw_one(frame: &mut Frame, row: Rect, app: &mut App, sized: Measured, marked: Option<usize>) {
    if let Some(index) = sized.item.index {
        let hovered = app.pointer.is_some_and(|pointer| row.contains(pointer));
        let style = match (marked == Some(index), hovered) {
            (true, _) => Some(app.colors.selected),
            (_, true) => Some(app.colors.hover),
            _ => None,
        };
        if let Some(style) = style {
            frame.buffer_mut().set_style(row, style);
        }
        app.hits.add(row, Target::Item(index));
    }
    match sized.item.thumbnail {
        Some(_) => draw_beside_a_thumbnail(frame, row, app, sized),
        None => draw_text(frame, row, app, sized),
    }
}

fn draw_beside_a_thumbnail(frame: &mut Frame, row: Rect, app: &mut App, sized: Measured) {
    let Size { width, height } = Thumbnail::SIZE;
    if let Some(thumbnail) = &sized.item.thumbnail {
        let place = Rect::new(row.x + PADDING, row.y, width, height).intersection(row);
        thumbnail.draw(frame, place, app);
    }
    let value_width = (sized.item.value.width() as u16).min(row.width);
    let text = Rect {
        x: row.x + PADDING + width + 1,
        width: row.width.saturating_sub(PADDING * 2 + width + 1),
        ..row
    }
    .intersection(row);
    let title_area = Rect {
        width: text.width.saturating_sub(value_width + 1),
        height: 1,
        ..text
    };
    frame.render_widget(sized.title, title_area.intersection(row));
    if value_width > 0 {
        let x = row.right().saturating_sub(value_width + 1);
        draw_value(
            frame,
            row,
            app,
            &sized.item,
            Rect::new(x, row.y, value_width, 1),
        );
    }
    if let Some((below, _)) = sized.below {
        let place = Rect {
            y: row.y + 1,
            height: 1,
            ..text
        };
        frame.render_widget(below, place.intersection(row));
    }
}

fn draw_value(frame: &mut Frame, row: Rect, app: &mut App, item: &Item, place: Rect) {
    let place = place.intersection(row);
    if let Some(target) = item.on_value.clone() {
        app.hits.add(place, target);
    }
    frame.render_widget(&item.value, place);
}

fn draw_text(frame: &mut Frame, row: Rect, app: &mut App, sized: Measured) {
    let title_area = Rect {
        x: row.x + PADDING,
        width: row.width.saturating_sub(PADDING * 2),
        height: sized.title_rows,
        ..row
    }
    .intersection(row);
    frame.render_widget(sized.title, title_area);

    let value_width = (sized.item.value.width() as u16).min(row.width);
    let mut below_at = row.y + sized.title_rows;
    if value_width > 0 {
        let value_y = match sized.value_is_beside {
            true => row.y,
            false => below_at,
        };
        let x = match sized.value_is_beside {
            true => row.right().saturating_sub(value_width + 1),
            false => row.x + INDENT.min(row.width),
        };
        let place = Rect::new(x, value_y, value_width, 1);
        draw_value(frame, row, app, &sized.item, place);
        below_at += u16::from(!sized.value_is_beside);
    }
    if let Some((below, rows)) = sized.below {
        let place = Rect::new(
            row.x + INDENT,
            below_at,
            row.width.saturating_sub(INDENT + 1),
            rows,
        )
        .intersection(row);
        frame.render_widget(below, place);
    }
}

pub fn blank() -> Item {
    Item::text(Span::raw(""))
}
