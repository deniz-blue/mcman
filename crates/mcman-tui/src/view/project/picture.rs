use ratatui::{layout::Size, text::Line, Frame};
use ratatui_image::sliced::{SignedPosition, SlicedImage};

use crate::{
    app::App,
    icons::Icon,
    pictures::{Held, PictureKey},
    view::scrolled_rows::Visible,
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
            let waiting = app.ui.icons().before(Icon::Busy, alt);
            let waiting = Line::styled(waiting, app.ui.colors.dim);
            frame.render_widget(waiting, place);
        }
        Some(Held::Failed) | None => {
            let words = Line::styled(alt.to_owned(), app.ui.colors.dim);
            frame.render_widget(words, place);
        }
    }
}

pub fn size(app: &App, key: &PictureKey, placeholder_rows: u16) -> Size {
    match app.ui.pictures.get(key) {
        Some(Held::Ready(protocol)) => protocol.size(),
        Some(Held::Loading) => Size::new(key.columns, placeholder_rows.min(key.rows)),
        Some(Held::Failed) | None => Size::new(key.columns, 1),
    }
}
