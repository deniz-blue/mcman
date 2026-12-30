use crate::{
    app::{App, ProjectFocus, ProjectView, Tab},
    hits::ClickTarget,
    view::tab_strip::TabStrip,
};

fn label(view: &ProjectView, tab: Tab) -> String {
    let count = view.count_in(tab);

    match tab {
        Tab::About => "About".to_owned(),
        Tab::Versions => format!("Versions {count}"),
        Tab::Gallery => format!("Gallery {count}"),
        Tab::Links => format!("Links {count}"),
    }
}

pub fn strip(app: &App, view: &ProjectView) -> TabStrip {
    let tabs = view.tabs();
    let chosen = tabs.iter().position(|tab| *tab == view.tab).unwrap_or(0);
    let tabs = tabs
        .into_iter()
        .map(|tab| (label(view, tab), ClickTarget::Tab(tab)))
        .collect();

    TabStrip {
        tabs,
        chosen,
        is_focused: app.project_focus(view) == ProjectFocus::Tabs,
    }
}
