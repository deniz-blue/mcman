use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{commands::UserCommand, App, Page},
    icons::Icon,
    view::{below, popup, tinted},
};

const WIDTH: u16 = 46;
const EDGE: usize = 1;
const ICON_COLUMN: usize = 3;

pub(super) fn place(app: &App, area: Rect) -> Rect {
    let shown = app.palette().map_or(0, |palette| palette.shown().len());
    let rows = u16::try_from(shown).unwrap_or(u16::MAX - popup::BORDERS - 1);
    let width = WIDTH.min(area.width);

    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y,
        width,
        height: (rows + 1 + popup::BORDERS).min(area.height),
    }
}

fn row(app: &App, command: &UserCommand, width: usize) -> Line<'static> {
    let icons = app.icons();
    let mut spans = vec![Span::raw(" ".repeat(EDGE))];
    let mut used = EDGE;

    if icons.has_pictures() {
        let icon = icons.icon(command.icon);
        let drawn = match icon.width() < ICON_COLUMN {
            true => icon,
            false => "",
        };
        spans.push(Span::styled(drawn, tinted(app, command.icon)));
        spans.push(Span::raw(" ".repeat(ICON_COLUMN - drawn.width())));
        used += ICON_COLUMN;
    }
    spans.push(Span::raw(command.name));
    used += command.name.width();

    let shortcut = command.shortcuts.first().map_or("", |first| first.shown);
    let gap = width.saturating_sub(used + shortcut.width() + EDGE);
    spans.push(Span::raw(" ".repeat(gap)));
    spans.push(Span::styled(shortcut, app.colors.dim));

    Line::from(spans)
}

pub(super) fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    let inside = popup::bordered(frame, place, app);
    let Page::Commands(palette) = app.page() else {
        return;
    };
    let prompt = format!(" {} ", app.icons().icon(Icon::Prompt));
    let typed_at = u16::try_from(prompt.width()).unwrap_or(u16::MAX);
    let prompt_area = Rect {
        height: inside.height.min(1),
        ..inside
    };
    let field = Rect {
        x: prompt_area.x + typed_at.min(prompt_area.width),
        width: prompt_area.width.saturating_sub(typed_at),
        ..prompt_area
    };
    let room = usize::from(field.width).saturating_sub(1);
    let scroll = palette.input.visual_scroll(room);
    let across = u16::try_from(scroll).unwrap_or(u16::MAX);
    let cursor = palette.input.visual_cursor().saturating_sub(scroll) as u16;
    let selected = palette.selected;
    let shown = palette.shown();
    frame.render_widget(Line::styled(prompt, app.colors.dim), prompt_area);
    frame.render_widget(
        Paragraph::new(palette.input.value()).scroll((0, across)),
        field,
    );
    if field.width > 0 {
        frame.set_cursor_position((field.x + cursor, field.y));
    }
    let lines = shown
        .into_iter()
        .map(|command| row(app, command, usize::from(inside.width)))
        .collect();

    popup::list(frame, below(inside, 1), app, lines, Some(selected));
}
