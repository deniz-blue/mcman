use ratatui::{
    layout::{Rect, Size},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_truncate::UnicodeTruncateStr;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    hits::Target,
    icons::Icon,
    view::{
        controls::{button, field, field_width, inside_a_field},
        thumbnail::Thumbnail,
    },
};

const PADDING: u16 = 1;
const INDENT: u16 = 4;
const WIDEST: u16 = 100;

#[derive(Clone, Copy)]
struct Field {
    mark: Option<Icon>,
    follows_the_title: bool,
}

pub struct Item {
    title: Line<'static>,
    value: Line<'static>,
    below: Option<(Line<'static>, usize)>,
    index: Option<usize>,
    on_value: Option<Target>,
    thumbnail: Option<Thumbnail>,
    field: Option<Field>,
    is_a_button: bool,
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
            field: None,
            is_a_button: false,
        }
    }

    pub fn button(index: usize, words: impl Into<Line<'static>>) -> Self {
        Self {
            is_a_button: true,
            ..Self::choice(index, words)
        }
    }

    pub fn with_field(self, value: impl Into<Line<'static>>, mark: Option<Icon>) -> Self {
        Self {
            field: Some(Field {
                mark,
                follows_the_title: false,
            }),
            ..self.with_value(value)
        }
    }

    pub fn with_field_after_the_title(
        self,
        value: impl Into<Line<'static>>,
        mark: Option<Icon>,
    ) -> Self {
        Self {
            field: Some(Field {
                mark,
                follows_the_title: true,
            }),
            ..self.with_value(value)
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

fn width_beside_a_thumbnail(width: u16) -> u16 {
    width.saturating_sub(PADDING * 2 + Thumbnail::SIZE.width + 1)
}

fn shortened(mut line: Line<'static>, width: u16) -> Line<'static> {
    let excess = line.width().saturating_sub(width.into());
    if let Some(first) = line.spans.first_mut().filter(|_| excess > 0) {
        let room = first.content.width().saturating_sub(excess + 1);
        let (kept, _) = first.content.unicode_truncate(room);
        first.content = format!("{}…", kept.trim_end()).into();
    }

    line
}

struct Measured {
    item: Item,
    title: Paragraph<'static>,
    title_rows: u16,
    value_width: u16,
    value_rows: u16,
    value_is_beside: bool,
    below: Option<(Paragraph<'static>, u16)>,
}

impl Measured {
    fn new(item: Item, width: u16, field_width: u16) -> Self {
        let text_width = width.saturating_sub(PADDING * 2);
        let has_thumbnail = item.thumbnail.is_some();
        let value_width = match item.field {
            Some(_) => field_width,
            None => (item.value.width() as u16).min(width),
        };
        let between = match item.field {
            Some(field) if field.follows_the_title => -1,
            _ => 2,
        };
        let taken = item.title.width() as isize + isize::try_from(value_width).unwrap_or(0);
        let value_is_beside =
            has_thumbnail || value_width == 0 || taken + between <= text_width as isize;
        let value_rows = match item.field {
            Some(_) => {
                let inside = inside_a_field(Rect::new(0, 0, value_width, 1)).width;
                let value = Paragraph::new(item.value.clone()).wrap(Wrap { trim: true });

                value.line_count(inside.max(1)).max(1) as u16
            }
            None => 1,
        };
        let title = match has_thumbnail {
            true => {
                let room = width_beside_a_thumbnail(width).saturating_sub(value_width + 1);

                shortened(item.title.clone(), room)
            }
            false => item.title.clone(),
        };
        let title = Paragraph::new(title).wrap(Wrap { trim: false });
        let title_rows = match has_thumbnail {
            true => 1,
            false => title.line_count(text_width).max(1) as u16,
        };
        let below_width = match has_thumbnail {
            true => width_beside_a_thumbnail(width),
            false => width.saturating_sub(INDENT + 1),
        };
        let below = item.below.as_ref().map(|(line, most)| {
            let line = match most {
                1 => shortened(line.clone(), below_width),
                _ => line.clone(),
            };
            let below = Paragraph::new(line).wrap(Wrap { trim: true });
            let rows = below.line_count(below_width).min(*most);

            (below, rows as u16)
        });

        Self {
            item,
            title,
            title_rows,
            value_width,
            value_rows,
            value_is_beside,
            below,
        }
    }

    fn rows_above_the_rest(&self) -> u16 {
        match self.value_is_beside {
            true => self.title_rows.max(self.value_rows),
            false => self.title_rows + self.value_rows,
        }
    }

    fn is_shown_whole_or_not_at_all(&self) -> bool {
        self.item.thumbnail.is_some() || self.below.is_some()
    }

    fn rows(&self) -> u16 {
        if self.item.thumbnail.is_some() {
            return Thumbnail::SIZE.height;
        }
        let below = self.below.as_ref().map_or(0, |(_, rows)| *rows);

        self.rows_above_the_rest() + below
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
    let widest_field = items
        .iter()
        .filter(|item| item.field.is_some())
        .map(|item| item.value.width())
        .max()
        .unwrap_or(0);
    let room = area.width.saturating_sub(INDENT + PADDING);
    let field_width = field_width(widest_field, room);
    let items: Vec<Measured> = items
        .into_iter()
        .map(|item| Measured::new(item, area.width, field_width))
        .collect();
    let first = first_shown(&items, selected, area.height);
    let mut y = area.y;

    for sized in items.into_iter().skip(first) {
        let height = sized.rows();
        let row = Rect { y, height, ..area }.intersection(area);
        let is_cut_off = row.height < height && y > area.y;
        if row.height == 0 || (is_cut_off && sized.is_shown_whole_or_not_at_all()) {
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
        if let Some(style) = style.filter(|_| !sized.item.is_a_button) {
            frame.buffer_mut().set_style(row, style);
        }
        app.hits.add(row, Target::Item(index));
    }
    if sized.item.is_a_button {
        let is_selected = marked.is_some() && marked == sized.item.index;
        button(frame, app, row, sized.item.title, is_selected, None);
        return;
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
        width: width_beside_a_thumbnail(row.width),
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
    let value_width = sized.value_width;
    let below_at = row.y + sized.rows_above_the_rest();
    frame.render_widget(sized.title, title_area);
    if value_width > 0 {
        let value_y = match sized.value_is_beside {
            true => row.y,
            false => row.y + sized.title_rows,
        };
        let follows_the_title = sized.item.field.is_some_and(|it| it.follows_the_title);
        let x = match sized.value_is_beside {
            true if follows_the_title => {
                row.x + PADDING + (sized.item.title.width() as u16).saturating_sub(1)
            }
            true => row.right().saturating_sub(value_width + 1),
            false => row.x + INDENT.min(row.width),
        };
        let place = Rect::new(x, value_y, value_width, sized.value_rows);
        match sized.item.field {
            Some(boxed) => {
                let value = Paragraph::new(sized.item.value).wrap(Wrap { trim: true });
                let place = place.intersection(row);
                field(frame, app, place, value, boxed.mark, None);
            }
            None => draw_value(frame, row, app, &sized.item, place),
        }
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
