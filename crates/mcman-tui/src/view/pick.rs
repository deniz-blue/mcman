use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    icons::Icon,
    view::{
        after_icons,
        list::{self, Item},
    },
};

const BETWEEN_COLUMNS: usize = 3;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(pick) = app.pick_page() else {
        return;
    };
    let icons = app.icons();
    let shown = pick.shown();
    let selected = pick.selected.min(shown.len().saturating_sub(1));
    let typed = pick.typed.as_ref().map(|input| input.value().to_owned());
    let status = match (&pick.problem, &pick.waiting_for) {
        (Some(problem), _) => {
            let problem = icons.before(Icon::Error, problem);
            Some(Line::styled(problem, app.colors.bad))
        }
        (None, Some(_)) => Some(Line::styled(icons.icon(Icon::Busy), app.colors.dim)),
        (None, None) => None,
    };
    let marks_of = |label: &str| {
        let logo = Icon::of_platform_named(label).filter(|_| icons.has_pictures());

        logo.map(|logo| [Icon::Platform, logo])
    };
    let width_of = |label: &str| {
        let marks = marks_of(label).into_iter().flatten();
        let marks: usize = marks.map(|mark| icons.icon(mark).width() + 1).sum();

        marks + label.width()
    };
    let labels = shown.iter().map(|option| width_of(&option.label)).max();
    let column = labels.unwrap_or(0) + BETWEEN_COLUMNS;
    let mut items: Vec<Item> = shown
        .into_iter()
        .enumerate()
        .map(|(index, option)| {
            let gap = " ".repeat(column.saturating_sub(width_of(&option.label)));
            let note = Span::styled(option.note, app.colors.dim);
            let mut spans = match marks_of(&option.label) {
                Some(marks) => after_icons(app, marks, &option.label),
                None => vec![Span::raw(option.label)],
            };
            spans.extend([Span::raw(gap), note]);
            let line = Line::from(spans);

            Item::choice(index, line)
        })
        .collect();
    items.extend(status.map(Item::text));

    let area = match typed {
        None => area,
        Some(typed) => {
            let prompt = Span::raw(format!(" {} ", icons.icon(Icon::Prompt)));
            let typed = match typed.is_empty() {
                true => Span::styled("type to find", app.colors.dim),
                false => Span::raw(typed),
            };
            let line = Line::from(vec![prompt, typed]);
            frame.render_widget(line, Rect { height: 1, ..area });

            Rect {
                y: area.y + 1.min(area.height),
                height: area.height.saturating_sub(1),
                ..area
            }
        }
    };

    list::draw(frame, area, app, items, selected);
}
