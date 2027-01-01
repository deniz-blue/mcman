use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect, Size},
    text::{Line, Span},
    widgets::{Paragraph, StatefulWidget, Widget, Wrap},
    Frame,
};
use unicode_truncate::UnicodeTruncateStr;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::ui::Ui,
    colors::Colors,
    hits::{ClickTarget, Hits},
    icons::{Icon, IconSet},
    pictures::{PictureKey, Pictures},
    view::{
        column,
        controls::{BoxedValue, Button, ButtonFace},
        thumbnail::{Thumbnail, ThumbnailImage},
    },
};

const PADDING: u16 = 1;
const INDENT: u16 = 4;
const WIDEST: u16 = 100;

#[derive(Clone, Copy)]
struct FieldStyle {
    mark: Option<Icon>,
    follows_the_title: bool,
}

pub struct ListItem {
    title: Line<'static>,
    value: Line<'static>,
    below: Option<(Line<'static>, usize)>,
    index: Option<usize>,
    on_value: Option<ClickTarget>,
    thumbnail: Option<Thumbnail>,
    field: Option<FieldStyle>,
    is_a_button: bool,
}

impl ListItem {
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
            field: Some(FieldStyle {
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
            field: Some(FieldStyle {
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

    pub fn with_button(mut self, value: impl Into<Line<'static>>, target: ClickTarget) -> Self {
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

    fn render_value(&self, place: Rect, buf: &mut Buffer, clicks: &mut Hits) {
        if let Some(target) = self.on_value.clone() {
            clicks.add(place, target);
        }
        (&self.value).render(place, buf);
    }
}

fn width_beside_a_thumbnail(width: u16) -> u16 {
    width.saturating_sub(PADDING * 2 + Thumbnail::SIZE.width + 1)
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

struct Measured {
    item: ListItem,
    title: Paragraph<'static>,
    title_rows: u16,
    value_width: u16,
    value_rows: u16,
    value_is_beside: bool,
    below: Option<(Paragraph<'static>, u16)>,
}

impl Measured {
    fn new(item: ListItem, width: u16, field_width: u16) -> Self {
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
                let inside = BoxedValue::inside(Rect::new(0, 0, value_width, 1)).width;
                let value = Paragraph::new(item.value.clone()).wrap(Wrap { trim: true });

                value.line_count(inside.max(1)).max(1) as u16
            }
            None => 1,
        };
        let title = if has_thumbnail {
            let room = width_beside_a_thumbnail(width).saturating_sub(value_width + 1);

            cut_to_width(item.title.clone(), room)
        } else {
            item.title.clone()
        };
        let title = Paragraph::new(title).wrap(Wrap { trim: false });
        let title_rows = if has_thumbnail {
            1
        } else {
            title.line_count(text_width).max(1) as u16
        };
        let below_width = if has_thumbnail {
            width_beside_a_thumbnail(width)
        } else {
            width.saturating_sub(INDENT + 1)
        };
        let below = item.below.as_ref().map(|(line, most)| {
            let line = match most {
                1 => cut_to_width(line.clone(), below_width),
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
        if self.value_is_beside {
            self.title_rows.max(self.value_rows)
        } else {
            self.title_rows + self.value_rows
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

#[derive(Clone, Copy)]
pub enum At {
    Selected(usize),
    ScrolledTo(usize),
}

impl At {
    fn index(self) -> usize {
        match self {
            Self::Selected(index) | Self::ScrolledTo(index) => index,
        }
    }

    fn marked(self) -> Option<usize> {
        match self {
            Self::Selected(index) => Some(index),
            Self::ScrolledTo(_) => None,
        }
    }
}

pub(crate) struct ListLook<'a> {
    pub colors: Colors,
    pub icons: IconSet,
    pub pointer: Option<Position>,
    pub pictures: &'a Pictures,
}

pub(crate) struct ItemList<'a> {
    pub items: Vec<ListItem>,
    pub look: ListLook<'a>,
}

pub(crate) struct ItemListState {
    pub at: At,
    pub clicks: Hits,
    pub wanted_pictures: Vec<PictureKey>,
}

impl ItemListState {
    pub(crate) fn at(at: At) -> Self {
        Self {
            at,
            clicks: Hits::default(),
            wanted_pictures: Vec::new(),
        }
    }
}

impl StatefulWidget for ItemList<'_> {
    type State = ItemListState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut ItemListState) {
        let area = Rect {
            width: area.width.min(WIDEST),
            ..area
        };
        let widest_field = self
            .items
            .iter()
            .filter(|item| item.field.is_some())
            .map(|item| item.value.width())
            .max()
            .unwrap_or(0);
        let room = area.width.saturating_sub(INDENT + PADDING);
        let field_width = BoxedValue::width_for(widest_field, room);
        let items: Vec<Measured> = self
            .items
            .into_iter()
            .map(|item| Measured::new(item, area.width, field_width))
            .collect();
        let heights: Vec<u16> = items.iter().map(Measured::rows).collect();
        let selected_item = items
            .iter()
            .position(|sized| sized.item.index == Some(state.at.index()));
        let places = column::places(area, &heights, selected_item.unwrap_or(0));

        for (sized, row) in items.into_iter().zip(places) {
            let Some(row) = row else {
                continue;
            };
            let is_cut_off = row.height < sized.rows() && row.y > area.y;
            if is_cut_off && sized.is_shown_whole_or_not_at_all() {
                continue;
            }
            sized.render(row, buf, &self.look, state);
        }
    }
}

impl Measured {
    fn render(self, row: Rect, buf: &mut Buffer, look: &ListLook, state: &mut ItemListState) {
        let marked = state.at.marked();
        if let Some(index) = self.item.index {
            let hovered = look.pointer.is_some_and(|pointer| row.contains(pointer));
            let style = match (marked == Some(index), hovered) {
                (true, _) => Some(look.colors.selected),
                (_, true) => Some(look.colors.hover),
                _ => None,
            };
            if let Some(style) = style.filter(|_| !self.item.is_a_button) {
                buf.set_style(row, style);
            }
            state.clicks.add(row, ClickTarget::Item(index));
        }
        if self.item.is_a_button {
            let is_selected = marked.is_some() && marked == self.item.index;
            let face = ButtonFace {
                is_selected,
                ..self.item.title.into()
            };
            let button = Button {
                face,
                colors: look.colors,
                pointer: look.pointer,
            };
            button.render(row, buf);
        } else if self.item.thumbnail.is_some() {
            self.render_beside_a_thumbnail(row, buf, look, state);
        } else {
            self.render_text(row, buf, look, &mut state.clicks);
        }
    }

    fn render_beside_a_thumbnail(
        self,
        row: Rect,
        buf: &mut Buffer,
        look: &ListLook,
        state: &mut ItemListState,
    ) {
        let Size { width, height } = Thumbnail::SIZE;
        if let Some(thumbnail) = &self.item.thumbnail {
            let place = Rect::new(row.x + PADDING, row.y, width, height).intersection(row);
            let held = thumbnail.key().and_then(|key| {
                let held = look.pictures.get(key);
                if held.is_none() {
                    state.wanted_pictures.push(key.clone());
                }

                held
            });
            let image = ThumbnailImage {
                held,
                empty: look.colors.dim,
            };
            image.render(place, buf);
        }
        let value_width = (self.item.value.width() as u16).min(row.width);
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
        self.title.render(title_area.intersection(row), buf);
        if value_width > 0 {
            let x = row.right().saturating_sub(value_width + 1);
            let place = Rect::new(x, row.y, value_width, 1).intersection(row);
            self.item.render_value(place, buf, &mut state.clicks);
        }
        if let Some((below, _)) = self.below {
            let place = Rect {
                y: row.y + 1,
                height: 1,
                ..text
            };
            below.render(place.intersection(row), buf);
        }
    }

    fn render_text(self, row: Rect, buf: &mut Buffer, look: &ListLook, clicks: &mut Hits) {
        let title_area = Rect {
            x: row.x + PADDING,
            width: row.width.saturating_sub(PADDING * 2),
            height: self.title_rows,
            ..row
        }
        .intersection(row);
        let value_width = self.value_width;
        let below_at = row.y + self.rows_above_the_rest();
        self.title.render(title_area, buf);
        if value_width > 0 {
            let value_y = if self.value_is_beside {
                row.y
            } else {
                row.y + self.title_rows
            };
            let follows_the_title = self.item.field.is_some_and(|it| it.follows_the_title);
            let x = if !self.value_is_beside {
                row.x + INDENT.min(row.width)
            } else if follows_the_title {
                row.x + PADDING + (self.item.title.width() as u16).saturating_sub(1)
            } else {
                row.right().saturating_sub(value_width + 1)
            };
            let place = Rect::new(x, value_y, value_width, self.value_rows).intersection(row);
            match self.item.field {
                Some(field) => {
                    let boxed = BoxedValue {
                        value: Paragraph::new(self.item.value).wrap(Wrap { trim: true }),
                        mark: field.mark.map(|mark| look.icons.icon(mark)),
                        colors: look.colors,
                    };
                    boxed.render(place, buf);
                }
                None => self.item.render_value(place, buf, clicks),
            }
        }
        if let Some((below, rows)) = self.below {
            let place = Rect::new(
                row.x + INDENT,
                below_at,
                row.width.saturating_sub(INDENT + 1),
                rows,
            )
            .intersection(row);
            below.render(place, buf);
        }
    }
}

impl Ui {
    pub(crate) fn draw_list(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        items: Vec<ListItem>,
        at: At,
    ) {
        let list = ItemList {
            items,
            look: ListLook {
                colors: self.colors,
                icons: self.icons(),
                pointer: self.mouse.at,
                pictures: &self.pictures,
            },
        };
        let mut state = ItemListState::at(at);
        frame.render_stateful_widget(list, area, &mut state);
        self.drawn.hits.append(state.clicks);
        for key in &state.wanted_pictures {
            self.pictures.want(key);
        }
    }
}

pub fn blank() -> ListItem {
    ListItem::text(Span::raw(""))
}
