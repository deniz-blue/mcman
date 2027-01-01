use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{App, ProjectFocus},
    hits::ClickTarget,
    pictures::{Fill, PictureKey},
    view::{bold, project::picture},
};

const ROWS_UNDER_THE_PICTURE: u16 = 3;
const BEFORE_THE_COUNTER: u16 = 2;
const ARROW: u16 = 3;

struct Caption {
    title: String,
    words: String,
    number: usize,
    count: usize,
    is_focused: bool,
}

impl Caption {
    fn draw(self, frame: &mut Frame, area: Rect, app: &mut App) {
        if self.is_focused {
            let band = Rect::new(area.x, area.y, area.width, 1).intersection(area);
            frame.buffer_mut().set_style(band, app.ui.colors.selected);
        }
        let counter = format!("{}/{}", self.number, self.count);
        let mut spans = vec![
            Span::styled("‹ ", bold()),
            Span::styled(counter.clone(), app.ui.colors.dim),
            Span::styled(" › ", bold()),
            Span::styled(format!(" {}", self.title), bold()),
        ];
        if self.count < 2 {
            spans.drain(..3);
        } else {
            let previous = Rect::new(area.x, area.y, ARROW, 1).intersection(area);
            let next = Rect::new(
                area.x + BEFORE_THE_COUNTER + counter.len() as u16,
                area.y,
                ARROW,
                1,
            );
            app.ui
                .drawn
                .hits
                .add(previous, ClickTarget::TurnPicture(-1));
            app.ui
                .drawn
                .hits
                .add(next.intersection(area), ClickTarget::TurnPicture(1));
        }
        let words = [
            Line::from(spans),
            Line::styled(self.words, app.ui.colors.dim),
        ];
        let place =
            Rect::new(area.x, area.y, area.width, ROWS_UNDER_THE_PICTURE).intersection(area);
        frame.render_widget(
            Paragraph::new(words.to_vec()).wrap(Wrap { trim: false }),
            place,
        );
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let count = page.project.gallery.len();
    let is_focused = app.project_focus(view) == ProjectFocus::Body;
    let Some(shown) = page.project.gallery.get(view.picture).cloned() else {
        return;
    };
    let number = view.picture + 1;
    let room = area.height.saturating_sub(ROWS_UNDER_THE_PICTURE);
    if room == 0 {
        return;
    }
    let key = PictureKey {
        url: shown.full_size_url,
        columns: area.width,
        rows: room,
        fill: Fill::Shrink,
    };
    app.ui.pictures.want(&key);
    let size = picture::size(app, &key, room);
    let place = Rect::new(
        area.x + area.width.saturating_sub(size.width) / 2,
        area.y,
        size.width,
        size.height,
    )
    .intersection(area);
    picture::draw(frame, place, app, &key, &shown.title);

    let under = area.y + size.height.min(room);
    let caption = Caption {
        title: shown.title,
        words: shown.caption,
        number,
        count,
        is_focused,
    };
    let below_the_picture = Rect {
        y: under,
        height: area.bottom().saturating_sub(under),
        ..area
    };
    caption.draw(frame, below_the_picture, app);
}
