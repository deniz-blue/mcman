use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::{
    app::{App, Mode},
    view::{bold, dim, selected, ACCENT},
};

fn downloads(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", count / 1_000),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::Search(search) = &app.mode else {
        return;
    };
    let [title, input, list] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);

    frame.render_widget(
        Line::from(vec![
            Span::styled(format!(" Modrinth {}s", search.kind.name()), bold()),
            Span::styled(format!("  {}", search.target), dim()),
            Span::styled(if search.searching { "  …" } else { "" }, dim()),
        ]),
        title,
    );
    let prompt = Line::from(vec![
        Span::styled(" ❯ ", Style::new().fg(ACCENT)),
        Span::raw(search.input.value()),
    ]);
    frame.render_widget(Paragraph::new(prompt), input);
    let cursor = 3 + search.input.visual_cursor() as u16;
    frame.set_cursor_position((input.x + cursor.min(input.width - 1), input.y));

    let items = search.hits.iter().map(|hit| {
        ListItem::new(vec![
            Line::from(vec![
                Span::raw(format!(" {}", hit.title)),
                Span::styled(format!("  {}", downloads(hit.downloads)), dim()),
            ]),
            Line::styled(format!("   {}", hit.description), dim()),
        ])
    });
    let mut state = ListState::default().with_selected(Some(search.selected));
    frame.render_stateful_widget(
        List::new(items).highlight_style(selected()),
        list,
        &mut state,
    );
}
