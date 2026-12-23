use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    app::App,
    hits::Target,
    pictures::{Fill, PictureKey},
    view::{bold, project::picture},
};

const ROWS_UNDER_THE_PICTURE: u16 = 3;
const BEFORE_THE_COUNTER: u16 = 2;
const ARROW: u16 = 3;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let count = page.gallery.len();
    let Some(shown) = page.gallery.get(view.picture).cloned() else {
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
    app.pictures.want(&key);
    let (columns, rows) = picture::size(app, &key, room);
    let place = Rect::new(
        area.x + area.width.saturating_sub(columns) / 2,
        area.y,
        columns,
        rows,
    )
    .intersection(area);
    app.hits
        .add(place, Target::Key(KeyEvent::from(KeyCode::Enter)));
    picture::draw(frame, place, 0, app, &key, &shown.title);

    let under = area.y + rows.min(room);
    let counter = format!("{number}/{count}");
    let mut spans = vec![
        Span::styled("‹ ", app.colors.accent),
        Span::styled(counter.clone(), app.colors.dim),
        Span::styled(" › ", app.colors.accent),
        Span::styled(format!(" {}", shown.title), bold()),
    ];
    if count < 2 {
        spans.drain(..3);
    } else {
        let previous = Rect::new(area.x, under, ARROW, 1).intersection(area);
        let next = Rect::new(
            area.x + BEFORE_THE_COUNTER + counter.len() as u16,
            under,
            ARROW,
            1,
        );
        app.hits
            .add(previous, Target::Key(KeyEvent::from(KeyCode::Left)));
        app.hits.add(
            next.intersection(area),
            Target::Key(KeyEvent::from(KeyCode::Right)),
        );
    }
    let words = [
        Line::from(spans),
        Line::styled(shown.caption, app.colors.dim),
    ];
    let place = Rect::new(area.x, under, area.width, ROWS_UNDER_THE_PICTURE).intersection(area);
    frame.render_widget(
        Paragraph::new(words.to_vec()).wrap(Wrap { trim: false }),
        place,
    );
}
