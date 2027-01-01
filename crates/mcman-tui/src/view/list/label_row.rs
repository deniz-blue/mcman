use ratatui::{
    buffer::Buffer,
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Widget, Wrap},
};

use crate::{
    app::ui::Ui,
    icons::Icon,
    view::{
        controls::BoxedValue,
        list::{
            cut_to_width, rows_taken, width_inside_the_padding, ListRow, RowPlace, ValueWords,
            INDENT, PADDING,
        },
        wrapped_keeping_indent,
    },
};

pub(crate) struct LabelRow {
    index: usize,
    label: Line<'static>,
    value: Option<LabelValue>,
    below: Option<Below>,
}

enum LabelValue {
    Words(ValueWords),
    Field {
        words: Line<'static>,
        mark: Option<Icon>,
        follows_the_label: bool,
    },
}

struct Below {
    words: Line<'static>,
    most_rows: usize,
}

impl Below {
    fn wrapped_to(&self, width: u16) -> Paragraph<'static> {
        let words = match self.most_rows {
            1 => cut_to_width(self.words.clone(), width),
            _ => self.words.clone(),
        };

        Paragraph::new(words).wrap(Wrap { trim: true })
    }

    fn rows_taken(&self, width: u16) -> u16 {
        let rows = self.wrapped_to(width).line_count(width);

        rows.min(self.most_rows) as u16
    }
}

struct LabelLayout {
    label_rows: u16,
    value_columns: u16,
    value_rows: u16,
    is_value_beside: bool,
}

impl LabelLayout {
    fn rows_above_the_below(&self) -> u16 {
        if self.is_value_beside {
            self.label_rows.max(self.value_rows)
        } else {
            self.label_rows + self.value_rows
        }
    }
}

impl LabelRow {
    pub(crate) fn new(index: usize, label: impl Into<Line<'static>>) -> Self {
        Self {
            index,
            label: label.into(),
            value: None,
            below: None,
        }
    }

    pub(crate) fn with_value(mut self, value: ValueWords) -> Self {
        self.value = Some(LabelValue::Words(value));
        self
    }

    pub(crate) fn with_words(self, words: impl Into<Line<'static>>) -> Self {
        self.with_value(ValueWords {
            words: words.into(),
            on_click: None,
        })
    }

    pub(crate) fn with_field(
        mut self,
        words: impl Into<Line<'static>>,
        mark: Option<Icon>,
    ) -> Self {
        self.value = Some(LabelValue::Field {
            words: words.into(),
            mark,
            follows_the_label: false,
        });
        self
    }

    pub(crate) fn with_field_after_the_label(
        mut self,
        words: impl Into<Line<'static>>,
        mark: Option<Icon>,
    ) -> Self {
        self.value = Some(LabelValue::Field {
            words: words.into(),
            mark,
            follows_the_label: true,
        });
        self
    }

    pub(crate) fn with_below(mut self, words: impl Into<Line<'static>>, most_rows: usize) -> Self {
        self.below = Some(Below {
            words: words.into(),
            most_rows,
        });
        self
    }

    fn layout(&self, width: u16, field_width: u16) -> LabelLayout {
        let (value_columns, value_rows, gap) = match &self.value {
            None => (0, 1, 2),
            Some(LabelValue::Words(value)) => (value.columns(width), 1, 2),
            Some(LabelValue::Field {
                words,
                follows_the_label,
                ..
            }) => {
                let inside = BoxedValue::inside(Rect::new(0, 0, field_width, 1)).width;
                let words = Paragraph::new(words.clone()).wrap(Wrap { trim: true });
                let gap = if *follows_the_label { -1 } else { 2 };

                (field_width, rows_taken(&words, inside.max(1)), gap)
            }
        };
        let text_width = width_inside_the_padding(width);
        let taken = self.label.width() as isize + isize::try_from(value_columns).unwrap_or(0);

        LabelLayout {
            label_rows: rows_taken(&wrapped_keeping_indent(self.label.clone()), text_width),
            value_columns,
            value_rows,
            is_value_beside: value_columns == 0 || taken + gap <= text_width as isize,
        }
    }

    fn below_width(width: u16) -> u16 {
        width.saturating_sub(INDENT + 1)
    }

    fn value_area(&self, row: Rect, layout: &LabelLayout) -> Rect {
        let follows_the_label = matches!(
            self.value,
            Some(LabelValue::Field {
                follows_the_label: true,
                ..
            })
        );
        let x = if !layout.is_value_beside {
            row.x + INDENT.min(row.width)
        } else if follows_the_label {
            row.x + PADDING + (self.label.width() as u16).saturating_sub(1)
        } else {
            row.right().saturating_sub(layout.value_columns + 1)
        };
        let y = if layout.is_value_beside {
            row.y
        } else {
            row.y + layout.label_rows
        };

        Rect::new(x, y, layout.value_columns, layout.value_rows).intersection(row)
    }
}

impl ListRow for LabelRow {
    fn height(&self, width: u16, field_width: u16) -> u16 {
        let below = self.below.as_ref();
        let below_rows = below.map_or(0, |below| below.rows_taken(Self::below_width(width)));

        self.layout(width, field_width).rows_above_the_below() + below_rows
    }

    fn render(self: Box<Self>, place: RowPlace, buf: &mut Buffer, ui: &mut Ui) {
        let row = place.area;
        let layout = self.layout(row.width, place.field_width);
        let value_area = self.value_area(row, &layout);
        let label_area = Rect {
            x: row.x + PADDING,
            width: width_inside_the_padding(row.width),
            height: layout.label_rows,
            ..row
        };
        wrapped_keeping_indent(self.label).render(label_area.intersection(row), buf);
        match self.value.filter(|_| layout.value_columns > 0) {
            Some(LabelValue::Field { words, mark, .. }) => {
                let icons = ui.icons();
                let boxed = BoxedValue {
                    value: Paragraph::new(words).wrap(Wrap { trim: true }),
                    mark: mark.map(|mark| icons.icon(mark)),
                    colors: ui.colors,
                };
                boxed.render(value_area, buf);
            }
            Some(LabelValue::Words(value)) => value.render(value_area, buf, ui),
            None => {}
        }
        if let Some(below) = self.below {
            let width = Self::below_width(row.width);
            let y = row.y + layout.rows_above_the_below();
            let area = Rect::new(row.x + INDENT, y, width, below.rows_taken(width));
            below.wrapped_to(width).render(area.intersection(row), buf);
        }
    }

    fn index(&self) -> Option<usize> {
        Some(self.index)
    }

    fn shows_whole_or_not_at_all(&self) -> bool {
        self.below.is_some()
    }

    fn field_value_width(&self) -> usize {
        match &self.value {
            Some(LabelValue::Field { words, .. }) => words.width(),
            Some(LabelValue::Words(_)) | None => 0,
        }
    }
}
