use ratatui::{
    buffer::Buffer,
    layout::{Rect, Size},
    text::Line,
    widgets::{Paragraph, Widget, Wrap},
};

use crate::{
    app::ui::Ui,
    view::{
        list::{cut_to_width, ListRow, RowPlace, ValueWords, PADDING},
        thumbnail::{Thumbnail, ThumbnailImage},
        wrapped_keeping_indent,
    },
};

pub(crate) struct ResultRow {
    pub index: usize,
    pub title: Line<'static>,
    pub thumbnail: Thumbnail,
    pub value: ValueWords,
    pub description: Option<Line<'static>>,
}

impl ResultRow {
    fn text_width(width: u16) -> u16 {
        width.saturating_sub(PADDING * 2 + Thumbnail::SIZE.width + 1)
    }

    fn draw_thumbnail(&self, row: Rect, buf: &mut Buffer, ui: &mut Ui) {
        let Size { width, height } = Thumbnail::SIZE;
        let area = Rect::new(row.x + PADDING, row.y, width, height).intersection(row);
        let key = self.thumbnail.key();
        if let Some(key) = key.filter(|key| ui.pictures.get(key).is_none()) {
            ui.pictures.want(key);
        }
        let image = ThumbnailImage {
            held: key.and_then(|key| ui.pictures.get(key)),
            empty: ui.colors.dim,
        };
        image.render(area, buf);
    }
}

impl ListRow for ResultRow {
    fn height(&self, _width: u16, _field_width: u16) -> u16 {
        Thumbnail::SIZE.height
    }

    fn render(self: Box<Self>, place: RowPlace, buf: &mut Buffer, ui: &mut Ui) {
        let row = place.area;
        self.draw_thumbnail(row, buf, ui);
        let text = Rect {
            x: row.x + PADDING + Thumbnail::SIZE.width + 1,
            width: Self::text_width(row.width),
            ..row
        };
        let value_columns = self.value.columns(row.width);
        let title_area = Rect {
            width: text.width.saturating_sub(value_columns + 1),
            height: 1,
            ..text
        };
        let title = cut_to_width(self.title, text.width.saturating_sub(value_columns + 1));
        wrapped_keeping_indent(title).render(title_area.intersection(row), buf);
        if value_columns > 0 {
            let x = row.right().saturating_sub(value_columns + 1);
            let area = Rect::new(x, row.y, value_columns, 1).intersection(row);
            self.value.render(area, buf, ui);
        }
        if let Some(description) = self.description {
            let line = cut_to_width(description, text.width);
            let area = Rect {
                y: row.y + 1,
                height: 1,
                ..text
            };
            Paragraph::new(line)
                .wrap(Wrap { trim: true })
                .render(area.intersection(row), buf);
        }
    }

    fn index(&self) -> Option<usize> {
        Some(self.index)
    }

    fn shows_whole_or_not_at_all(&self) -> bool {
        true
    }
}
