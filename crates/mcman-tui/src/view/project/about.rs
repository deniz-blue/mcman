use std::rc::Rc;

use mcman_editing::{describe::Support, providers::PublishedProject};
use ratatui::{
    layout::{Rect, Size},
    style::Modifier,
    text::Line,
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, LaidOutBody, ProjectView, ROWS_KEPT_FOR_A_LATE_PICTURE},
    hits::ClickTarget,
    markdown::{self, Bases, BodyPicture, MarkdownBlock},
    pictures::{Held, PictureKey},
    view::{project::picture, scrolled_rows::Visible, wrapped_rows},
};

const GAP: u16 = 1;

pub struct PlacedPicture {
    within_the_body: Rect,
    key: PictureKey,
    picture: BodyPicture,
}

pub enum AboutPart<'a> {
    Line { row: u16, line: &'a Line<'static> },
    Picture(PlacedPicture),
}

pub struct AboutBody<'a> {
    parts: Vec<AboutPart<'a>>,
    rows: u16,
}

fn columns_if_shown_as_words(app: &App, picture: &BodyPicture, key: &PictureKey) -> Option<u16> {
    let is_words =
        !app.ui.pictures.are_shown() || matches!(app.ui.pictures.get(key), Some(Held::Failed));

    is_words.then(|| picture.alt.width() as u16)
}

pub fn flow<'a>(app: &mut App, blocks: &'a [MarkdownBlock], width: u16) -> AboutBody<'a> {
    let mut parts = Vec::new();
    let mut y = 0;
    let mut last_painted = None;

    for block in blocks {
        let pictures = match block {
            MarkdownBlock::Text(line) => {
                parts.push(AboutPart::Line { row: y, line });
                y += 1;
                continue;
            }
            MarkdownBlock::Pictures(pictures) => pictures,
        };
        let (mut x, mut tallest) = (0, 0);

        for picture in pictures {
            let key = app.body_picture_key(&picture.url, picture.width);
            app.ui.pictures.want(&key);
            let size = match columns_if_shown_as_words(app, picture, &key) {
                Some(columns) => Size::new(columns.min(width), 1),
                None if last_painted == Some(picture.nth_in_body) => continue,
                None => {
                    last_painted = Some(picture.nth_in_body);
                    picture::size(app, &key, ROWS_KEPT_FOR_A_LATE_PICTURE)
                }
            };
            if x > 0 && x + size.width > width {
                (x, y, tallest) = (0, y + tallest, 0);
            }
            parts.push(AboutPart::Picture(PlacedPicture {
                within_the_body: Rect::new(x, y, size.width, size.height),
                key,
                picture: picture.clone(),
            }));
            x += size.width + GAP;
            tallest = tallest.max(size.height);
        }
        y += tallest;
    }

    AboutBody { parts, rows: y }
}

pub fn laid_out(app: &mut App, width: u16) -> Option<Rc<[MarkdownBlock]>> {
    let view = app.project()?;
    if let Some(laid_out) = &view.laid_out {
        if laid_out.for_width == width {
            return Some(Rc::clone(&laid_out.blocks));
        }
    }
    let page = view.loaded()?;
    let blocks: Rc<[MarkdownBlock]> =
        markdown::blocks(&page.body, &Bases::of(page), width, &app.ui.colors).into();
    app.project_mut()?.laid_out = Some(LaidOutBody {
        for_width: width,
        blocks: Rc::clone(&blocks),
    });

    Some(blocks)
}

fn draw_placed(frame: &mut Frame, area: Rect, app: &mut App, placed: &PlacedPicture, scroll: u16) {
    let within = placed.within_the_body;
    let skipped = scroll.saturating_sub(within.y);
    if skipped >= within.height {
        return;
    }
    let top = area.y + within.y.saturating_sub(scroll);
    let place = Rect::new(
        area.x + within.x,
        top,
        within.width,
        within.height - skipped,
    )
    .intersection(area);
    if place.is_empty() {
        return;
    }
    if matches!(app.ui.pictures.get(&placed.key), Some(Held::Loading)) {
        app.ui.pictures.mark_shown_empty(&placed.picture.url);
    }
    picture::draw(
        frame,
        Visible { place, skipped },
        app,
        &placed.key,
        &placed.picture.alt,
    );
    if let Some(link) = &placed.picture.link {
        app.ui
            .drawn
            .hits
            .add(place, ClickTarget::Link(link.clone()));
        if !matches!(app.ui.pictures.get(&placed.key), Some(Held::Ready(_))) {
            let style = app.ui.colors.accent.add_modifier(Modifier::UNDERLINED);
            frame.buffer_mut().set_style(place, style);
        }
    }
}

fn facts(project: &PublishedProject) -> Vec<Line<'static>> {
    let side = |name: &str, support: Option<Support>| {
        let support = support?;

        Some(format!("{name} {support}"))
    };
    let licence = project.licence.as_ref().map(|licence| licence.name.clone());
    let terms = [
        side("client", project.client),
        side("server", project.server),
        licence,
    ];
    let terms: Vec<String> = terms.into_iter().flatten().collect();

    [project.categories.join(", "), terms.join("   ")]
        .into_iter()
        .filter(|words| !words.is_empty())
        .map(Line::from)
        .collect()
}

fn draw_parts(frame: &mut Frame, area: Rect, app: &mut App, parts: Vec<AboutPart>, scroll: u16) {
    for part in parts {
        match part {
            AboutPart::Line { row, line } => {
                if row >= scroll && row - scroll < area.height {
                    let place = Rect::new(area.x, area.y + row - scroll, area.width, 1);
                    frame.render_widget(line, place);
                }
            }
            AboutPart::Picture(placed) => {
                if placed.within_the_body.y < scroll.saturating_add(area.height) {
                    draw_placed(frame, area, app, &placed, scroll);
                }
            }
        }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    if app.project().is_some_and(|view| !view.is_body_shown) {
        return frame.render_widget(app.ui.busy_line(), area);
    }
    let Some(blocks) = laid_out(app, area.width) else {
        return;
    };
    let body = flow(app, &blocks, area.width);
    let Some(page) = app.project().and_then(ProjectView::loaded) else {
        return;
    };
    let facts = Paragraph::new(facts(&page.project))
        .style(app.ui.colors.dim)
        .wrap(Wrap { trim: true });
    let facts_at = body.rows + u16::from(body.rows > 0);
    let facts_rows = wrapped_rows(&facts, area.width.max(1));
    let total = facts_at.saturating_add(facts_rows);
    let Some(view) = app.project_mut() else {
        return;
    };
    view.scroll = view.scroll.min(total.saturating_sub(area.height));
    let scroll = view.scroll;
    let top = facts_at.saturating_sub(scroll).min(area.height);
    let place = Rect {
        y: area.y + top,
        height: area.height - top,
        ..area
    };
    frame.render_widget(facts.scroll((scroll.saturating_sub(facts_at), 0)), place);
    draw_parts(frame, area, app, body.parts, scroll);
}
