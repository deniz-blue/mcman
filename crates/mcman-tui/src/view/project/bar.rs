use mcman_edit::Entry;
use ratatui::crossterm::event::KeyCode;

use crate::{
    app::{App, ProjectView, Tab},
    view::footer::{Hint, Look},
};

fn button(key: &'static str, label: &str, code: KeyCode) -> Hint {
    Hint::new(key, label, code, Look::Button)
}

fn changes_to_entry(app: &App, view: &ProjectView, entry: &Entry) -> Vec<Hint> {
    let mut buttons = Vec::new();

    if entry.actions.remove {
        let remove = Hint::new("d", "Remove", KeyCode::Char('d'), Look::RemoveButton);
        buttons.push(remove);
    }
    if view.tab == Tab::Versions {
        return buttons;
    }
    if let Some(release) = app.newer(entry).filter(|_| entry.actions.update) {
        let label = format!("Update {}", release.version_number);
        buttons.push(button("u", &label, KeyCode::Char('u')));
    }
    if app.can_change_version(view, entry) {
        buttons.push(button("v", "Change version", KeyCode::Char('v')));
    }

    buttons
}

fn on_highlighted(app: &App, view: &ProjectView, entry: Option<&Entry>) -> Option<Hint> {
    let has_rows = app.rows_in_tab(view) > 0;

    match view.tab {
        Tab::About => None,
        Tab::Gallery => {
            let label = if view.is_enlarged {
                "Shrink"
            } else {
                "Enlarge"
            };

            Some(button("enter", label, KeyCode::Enter))
        }
        Tab::Versions => {
            let release = app.release_to_use(view)?;
            let (verb, look) = match entry {
                Some(_) => ("Use", Look::Button),
                None => ("Add", Look::AddButton),
            };
            let label = format!("{verb} {}", release.version_number);

            Some(Hint::new("enter", &label, KeyCode::Enter, look))
        }
        Tab::Needs | Tab::Links => has_rows.then(|| button("enter", "Open", KeyCode::Enter)),
    }
}

pub fn actions(app: &App, view: &ProjectView) -> Vec<Hint> {
    let entry = app.entry_shown(view);
    let mut buttons = match &entry {
        Some(entry) => changes_to_entry(app, view, entry),
        None if app.can_add(view) && view.tab != Tab::Versions => {
            let add = Hint::new("a", "Add", KeyCode::Char('a'), Look::AddButton);

            vec![add]
        }
        None => Vec::new(),
    };
    buttons.extend(on_highlighted(app, view, entry.as_ref()));
    if entry.is_some_and(|entry| entry.actions.set_side) {
        buttons.push(button("s", "Side", KeyCode::Char('s')));
    }

    buttons
}
