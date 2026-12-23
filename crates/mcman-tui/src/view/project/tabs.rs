use mcman_ops::editing::Need;
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::Span,
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Needed, ProjectView, Tab},
    hits::Target,
};

const GAP: u16 = 3;

fn needs_name(app: &App, view: &ProjectView) -> String {
    let needed = app.needed(view);
    let needing = needed
        .iter()
        .filter(|needed| matches!(needed, Needed::NeededBy(..)))
        .count();
    let required = needed
        .iter()
        .filter(
            |needed| matches!(needed, Needed::Dependency(wanted) if wanted.need == Need::Required),
        )
        .count();

    match (needed.len() - needing, needing) {
        (0, needing) => format!("Needed by {needing}"),
        (_, 0) if required > 0 => format!("Needs {required}"),
        (dependencies, 0) => format!("Works with {dependencies}"),
        _ => "Dependencies".to_owned(),
    }
}

fn name(app: &App, view: &ProjectView, tab: Tab) -> String {
    let page = view.loaded();

    match tab {
        Tab::About => "About".to_owned(),
        Tab::Gallery => format!("Gallery {}", page.map_or(0, |page| page.gallery.len())),
        Tab::Versions => format!("Versions {}", page.map_or(0, |page| page.releases.len())),
        Tab::Needs => needs_name(app, view),
        Tab::Links => format!("Links {}", page.map_or(0, |page| page.links.len())),
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) -> u16 {
    let Some(view) = app.project() else {
        return 0;
    };
    let tabs = app.tabs(view);
    if tabs.len() < 2 || area.height == 0 {
        return 0;
    }
    let chosen = view.tab;
    let named: Vec<(Tab, String)> = tabs
        .into_iter()
        .map(|tab| (tab, name(app, view, tab)))
        .collect();
    let (mut x, mut y) = (area.x, area.y);

    for (tab, words) in named {
        let width = words.width() as u16;
        if x > area.x && x + width > area.right() {
            (x, y) = (area.x, y + 1);
        }
        let place = Rect::new(x, y, width, 1).intersection(area);
        let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (tab == chosen, hovered) {
            (true, _) => Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            (false, true) => Style::new(),
            (false, false) => app.colors.dim,
        };
        app.hits.add(place, Target::Tab(tab));
        frame.render_widget(Span::styled(words, style), place);
        x += width + GAP;
    }

    y + 1 - area.y
}
