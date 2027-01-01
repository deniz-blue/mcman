use ratatui::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};

use crate::{
    app::ui::Ui,
    view::{
        list::{rows_taken, width_inside_the_padding, ListRow, RowPlace, PADDING},
        wrapped_keeping_indent,
    },
};

pub(crate) struct TextRow {
    words: Line<'static>,
}

impl TextRow {
    pub(crate) fn new(words: impl Into<Line<'static>>) -> Self {
        Self {
            words: words.into(),
        }
    }

    pub(crate) fn blank() -> Self {
        Self::new("")
    }
}

impl ListRow for TextRow {
    fn height(&self, width: u16, _field_width: u16) -> u16 {
        let words = wrapped_keeping_indent(self.words.clone());

        rows_taken(&words, width_inside_the_padding(width))
    }

    fn render(self: Box<Self>, place: RowPlace, buf: &mut Buffer, _ui: &mut Ui) {
        let inside = Rect {
            x: place.area.x + PADDING,
            width: width_inside_the_padding(place.area.width),
            ..place.area
        };
        wrapped_keeping_indent(self.words).render(inside.intersection(place.area), buf);
    }
}
