use ratatui::{
    buffer::Buffer,
    layout::{Rect, Size},
    style::Style,
    text::Line,
    widgets::{Paragraph, Widget},
};

use crate::{
    art,
    pictures::{Held, PictureKey},
};

pub enum Thumbnail {
    Picture(PictureKey),
    Empty,
}

impl Thumbnail {
    pub const SIZE: Size = Size::new(4, 2);

    pub(crate) fn key(&self) -> Option<&PictureKey> {
        match self {
            Self::Picture(key) => Some(key),
            Self::Empty => None,
        }
    }
}

pub(crate) struct ThumbnailImage<'a> {
    pub held: Option<&'a Held>,
    pub empty: Style,
}

impl Widget for ThumbnailImage<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if let Some(Held::Ready(picture)) = self.held {
            return art::stamp_within(buf, area, picture);
        }
        let frame = vec![Line::from("╭──╮"), Line::from("╰──╯")];
        Paragraph::new(frame).style(self.empty).render(area, buf);
    }
}
