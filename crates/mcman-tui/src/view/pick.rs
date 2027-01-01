use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::App,
    icons::Icon,
    view::list::{label_row::LabelRow, text_row::TextRow, ItemList, ListPosition},
};

const BETWEEN_COLUMNS: usize = 3;

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(pick) = app.pick_page() else {
        return;
    };
    let icons = app.ui.icons();
    let shown = pick.shown();
    let selected = pick.selected.min(shown.len().saturating_sub(1));
    let typed = pick.typed.as_ref().map(|input| input.value().to_owned());
    let status = match (&pick.problem, &pick.waiting_for) {
        (Some(problem), _) => {
            let problem = icons.before(Icon::Error, problem);
            Some(Line::styled(problem, app.ui.colors.bad))
        }
        (None, Some(_)) => Some(Line::styled(icons.icon(Icon::Busy), app.ui.colors.dim)),
        (None, None) => None,
    };
    let labels = shown.iter().map(|option| option.label.width()).max();
    let column = labels.unwrap_or(0) + BETWEEN_COLUMNS;
    let mut list: ItemList = shown
        .into_iter()
        .enumerate()
        .map(|(index, option)| {
            let gap = " ".repeat(column.saturating_sub(option.label.width()));
            let note = Span::styled(option.note, app.ui.colors.dim);
            let line = Line::from(vec![Span::raw(option.label), Span::raw(gap), note]);

            LabelRow::new(index, line)
        })
        .collect();
    if let Some(status) = status {
        list.push(TextRow::new(status));
    }

    let area = match typed {
        None => area,
        Some(typed) => {
            let prompt = Span::raw(format!(" {} ", icons.icon(Icon::Prompt)));
            let typed = if typed.is_empty() {
                Span::styled("type to find", app.ui.colors.dim)
            } else {
                Span::raw(typed)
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

    let list = list.at(ListPosition::Selected(selected));
    frame.render_stateful_widget(list, area, &mut app.ui);
}
