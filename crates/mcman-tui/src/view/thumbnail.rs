use ratatui::{
    layout::{Rect, Size},
    text::Line,
    widgets::Paragraph,
    Frame,
};

use crate::{
    app::App,
    art,
    pictures::{Held, PictureKey},
};

pub enum Thumbnail {
    Picture(PictureKey),
    Empty,
}

impl Thumbnail {
    pub const SIZE: Size = Size::new(4, 2);

    pub fn draw(&self, frame: &mut Frame, place: Rect, app: &mut App) {
        if let Self::Picture(key) = self {
            app.pictures.want(key);
            if let Some(Held::Ready(picture)) = app.pictures.get(key) {
                return art::stamp_within(frame, place, picture);
            }
        }
        let empty = vec![Line::from("╭──╮"), Line::from("╰──╯")];
        frame.render_widget(Paragraph::new(empty).style(app.colors.dim), place);
    }
}
