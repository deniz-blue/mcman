use ratatui::{text::Line, Frame};
use ratatui_image::sliced::{SignedPosition, SlicedImage};

use crate::{
    app::App,
    pictures::{Held, PictureKey},
    view::column::Visible,
};

pub fn draw(
    frame: &mut Frame,
    visible: impl Into<Visible>,
    app: &App,
    key: &PictureKey,
    alt: &str,
) {
    let Visible { place, skipped } = visible.into();
    match app.ui.pictures.get(key) {
        Some(Held::Ready(protocol)) => {
            let up = i16::try_from(skipped).unwrap_or(i16::MAX);
            let position = SignedPosition::from((0, -up));
            frame.render_widget(SlicedImage::new(protocol, position), place);
        }
        Some(Held::Loading) => {
            let waiting = Line::styled(format!("⏳ {alt}"), app.ui.colors.dim);
            frame.render_widget(waiting, place);
        }
        Some(Held::Failed) | None => {
            let words = Line::styled(alt.to_owned(), app.ui.colors.dim);
            frame.render_widget(words, place);
        }
    }
}

pub fn size(app: &App, key: &PictureKey, placeholder_rows: u16) -> (u16, u16) {
    match app.ui.pictures.get(key) {
        Some(Held::Ready(protocol)) => (protocol.size().width, protocol.size().height),
        Some(Held::Loading) => (key.columns, placeholder_rows.min(key.rows)),
        Some(Held::Failed) | None => (key.columns, 1),
    }
}
