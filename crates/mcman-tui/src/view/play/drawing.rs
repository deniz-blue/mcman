use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};
use tui_input::Input;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    hits::ClickTarget,
    icons::Icon,
    view::{
        play::parts::{button_places, Cell, Drawn, Part, PlayButton},
        scrolled_rows::Visible,
        spinner::Spinner,
        text_field, wrapped_keeping_indent,
    },
};

fn draw_prompt(frame: &mut Frame, place: Rect, app: &App, input: &Input) {
    let prompt = format!("{} ", app.ui.icons().icon(Icon::Prompt));
    let before = prompt.width() as u16;
    let typed = Rect {
        x: place.x + before,
        width: place.width.saturating_sub(before),
        ..place
    }
    .intersection(place);
    frame.render_widget(Line::styled(prompt, app.ui.colors.accent), place);
    let cursor = text_field(frame, typed, input, Span::default(), Style::new());
    frame.set_cursor_position(cursor);
}

fn inside_the_margins(place: Rect) -> Rect {
    Rect {
        x: place.x + 1,
        width: place.width.saturating_sub(2),
        ..place
    }
}

fn draw_buttons(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    buttons: Vec<PlayButton>,
    visible: Visible,
) {
    let Visible { place, skipped } = visible;
    let places = button_places(&buttons, inside_the_margins(place).width);
    for (one, within) in buttons.into_iter().zip(places) {
        let Some(y) = within.y.checked_sub(skipped) else {
            continue;
        };
        let at = Rect {
            x: place.x + within.x,
            y: place.y + y,
            width: place.width.saturating_sub(within.x),
            height: 1,
        }
        .intersection(area);
        if at.is_empty() {
            continue;
        }
        let target = Some(ClickTarget::Play(one.focus));
        one.face.draw(&mut app.ui, frame, at, target);
    }
}

fn draw_cells(frame: &mut Frame, app: &mut App, cells: Vec<Cell>, visible: Visible) {
    let Visible { place, skipped } = visible;
    let inside = inside_the_margins(place);
    for cell in cells {
        let at = Rect {
            x: inside.x + cell.x,
            width: cell.width,
            ..place
        }
        .intersection(inside);
        if at.is_empty() {
            continue;
        }
        match cell.drawn {
            Drawn::Words(text) => {
                frame.render_widget(wrapped_keeping_indent(text).scroll((skipped, 0)), at);
            }
            Drawn::Spinner => {
                frame.render_widget(Spinner::now(&app.ui), Rect { height: 1, ..at });
            }
        }
        if let Some(target) = cell.target {
            app.ui.drawn.hits.add(Rect { height: 1, ..at }, target);
        }
    }
}

pub(super) fn draw_part(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    part: Part,
    visible: Visible,
) {
    let place = visible.place;
    match part {
        Part::Gap => {}
        Part::Prompt(input) => draw_prompt(frame, inside_the_margins(place), app, &input),
        Part::Buttons(buttons) => draw_buttons(frame, area, app, buttons, visible),
        Part::Row {
            cells,
            target,
            is_selected,
        } => {
            let highlight = app.ui.highlight_of(place, is_selected);
            if let Some(highlight) = highlight.filter(|_| is_selected || target.is_some()) {
                frame.buffer_mut().set_style(place, highlight);
            }
            if let Some(target) = target {
                app.ui.drawn.hits.add(place, target);
            }
            draw_cells(frame, app, cells, visible);
        }
    }
}
