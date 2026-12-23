use std::rc::Rc;

use ratatui::{layout::Rect, text::Line, Frame};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{bases_of, App, ROWS_KEPT_FOR_A_LATE_PICTURE},
    hits::Target,
    markdown::{self, Block, BodyPicture},
    pictures::{Held, PictureKey},
    view::project::picture,
};

const GAP: u16 = 1;

struct Placed {
    x: u16,
    y: u16,
    columns: u16,
    rows: u16,
    key: PictureKey,
    picture: BodyPicture,
}

enum Item<'a> {
    Line(u16, &'a Line<'static>),
    Picture(Placed),
}

fn words_of(app: &App, picture: &BodyPicture, key: &PictureKey) -> Option<u16> {
    let is_words = !app.pictures.are_shown() || matches!(app.pictures.get(key), Some(Held::Failed));

    is_words.then(|| picture.alt.width() as u16)
}

fn flow<'a>(app: &mut App, blocks: &'a [Block], width: u16) -> (Vec<Item<'a>>, u16) {
    let mut items = Vec::new();
    let mut y = 0;

    for block in blocks {
        let pictures = match block {
            Block::Text(line) => {
                items.push(Item::Line(y, line));
                y += 1;
                continue;
            }
            Block::Pictures(pictures) => pictures,
        };
        let (mut x, mut tallest) = (0, 0);

        for picture in pictures {
            let key = app.body_picture_key(&picture.url, picture.width);
            app.pictures.want(&key);
            let (columns, rows) = match words_of(app, picture, &key) {
                Some(columns) => (columns.min(width), 1),
                None => picture::size(app, &key, ROWS_KEPT_FOR_A_LATE_PICTURE),
            };
            if x > 0 && x + columns > width {
                (x, y, tallest) = (0, y + tallest, 0);
            }
            items.push(Item::Picture(Placed {
                x,
                y,
                columns,
                rows,
                key,
                picture: picture.clone(),
            }));
            x += columns + GAP;
            tallest = tallest.max(rows);
        }
        y += tallest;
    }

    (items, y)
}

fn laid_out(app: &mut App, width: u16) -> Option<Rc<[Block]>> {
    let view = app.project()?;
    if let Some((for_width, blocks)) = &view.laid_out {
        if *for_width == width {
            return Some(Rc::clone(blocks));
        }
    }
    let page = view.loaded()?;
    let blocks: Rc<[Block]> =
        markdown::blocks(&page.body, &bases_of(page), width, &app.colors).into();
    app.project_mut()?.laid_out = Some((width, Rc::clone(&blocks)));

    Some(blocks)
}

fn draw_placed(frame: &mut Frame, area: Rect, app: &mut App, placed: Placed, scroll: u16) {
    let skipped = scroll.saturating_sub(placed.y);
    if skipped >= placed.rows {
        return;
    }
    let top = area.y + placed.y.saturating_sub(scroll);
    let place = Rect::new(
        area.x + placed.x,
        top,
        placed.columns,
        placed.rows - skipped,
    )
    .intersection(area);
    if place.is_empty() {
        return;
    }
    if matches!(app.pictures.get(&placed.key), Some(Held::Loading)) {
        app.pictures.mark_shown_empty(&placed.picture.url);
    }
    if let Some(link) = &placed.picture.link {
        app.hits.add(place, Target::Link(link.clone()));
    }
    picture::draw(frame, place, skipped, app, &placed.key, &placed.picture.alt);
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    if app.project().is_some_and(|view| !view.is_body_shown) {
        return frame.render_widget(Line::styled("⏳", app.colors.dim), area);
    }
    let Some(blocks) = laid_out(app, area.width) else {
        return;
    };
    let (items, total) = flow(app, &blocks, area.width);
    let Some(view) = app.project_mut() else {
        return;
    };
    view.scroll = view.scroll.min(total.saturating_sub(area.height));
    let scroll = view.scroll;

    for item in items {
        match item {
            Item::Line(y, line) if y >= scroll && y - scroll < area.height => {
                let place = Rect::new(area.x, area.y + y - scroll, area.width, 1);
                frame.render_widget(line, place);
            }
            Item::Picture(placed) if placed.y < scroll.saturating_add(area.height) => {
                draw_placed(frame, area, app, placed, scroll);
            }
            _ => {}
        }
    }
}
