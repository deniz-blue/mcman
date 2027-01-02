use mcman_edit::Entry;
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::AddonKind;
use mcman_ops::pull::change::{Change, Event, PullAction};
use mcman_output::named_colors::CHANGED_MARK;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, PlayFocus, PlaySession, Question},
    hits::ClickTarget,
    icons::Icon,
    view::{
        addon_icon, after_icon, counted,
        play::parts::{second_column, Cell, Part},
    },
};

const CHANGE_DETAILS: u16 = 30;
const CHECKBOX: u16 = 3;
const NAME_OF_A_CHANGE: u16 = 6;
const MOVED_IN: u16 = 4;

fn kind_of_the_mod(app: &App, change: &Change) -> Option<AddonKind> {
    let is_a_mod = change.files.iter().any(|file| {
        file.as_path()
            .extension()
            .is_some_and(|extension| extension == "jar")
    });
    if !is_a_mod {
        return None;
    }
    match &change.action {
        PullAction::Add(added) | PullAction::Replace { with: added, .. } => {
            Some(added.addon.source.kind())
        }
        PullAction::SetVersion { entry, .. } | PullAction::Remove { entry, .. } => {
            Entry::addon_named(&app.pack.entries, &entry.name)?.addon_kind()
        }
        PullAction::CopyToProject { .. } | PullAction::ByHand { .. } => None,
    }
}

fn mark_of(app: &App, event: Event) -> Span<'static> {
    match event {
        Event::Added => Span::styled("+", app.ui.colors.good),
        Event::Removed | Event::Disabled => Span::styled("-", app.ui.colors.bad),
        Event::NewVersion | Event::Changed | Event::Renamed => {
            Span::styled("~", app.ui.colors.tint(CHANGED_MARK))
        }
    }
}

fn detail_of(change: &Change) -> String {
    match (change.event, &change.new_version, change.changed_lines) {
        (Event::Removed, ..) => "deleted".to_owned(),
        (Event::Disabled | Event::Renamed, ..) => change.event.to_string(),
        (_, Some(version), _) => version.clone(),
        (_, None, Some(lines)) => counted(lines, "line"),
        (Event::Changed, None, None) => change.event.to_string(),
        (Event::Added | Event::NewVersion, None, None) => String::new(),
    }
}

fn name_of_the_change(change: &Change) -> String {
    if change.is_a_folder_of_files() {
        format!("{} new files in {}", change.files.len(), change.path)
    } else {
        change.display_name.clone()
    }
}

fn checkbox(app: &App, picked: usize, of: usize) -> Line<'static> {
    match picked {
        0 => Line::styled("[ ]", app.ui.colors.dim),
        _ if picked == of => Line::styled("[x]", app.ui.colors.good),
        _ => Line::styled("[-]", app.ui.colors.good),
    }
}

fn notes_about(change: &Change, is_selected: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if let PullAction::ByHand { reason } = &change.action {
        notes.push(reason.to_string());
    }
    if change.is_conflict {
        notes.push("the project changed it too".to_owned());
    }
    if is_selected && !change.also_reaches.is_empty() {
        notes.push(format!("also in {}", change.also_reaches.join(", ")));
    }

    notes
}

fn change_row(app: &App, session: &PlaySession, change: &Change, width: u16, column: u16) -> Part {
    let focus = PlayFocus::Change(change.path.clone());
    let is_selected = session.selected().as_ref() == Some(&focus);
    let name = name_of_the_change(change);
    let mut name = match kind_of_the_mod(app, change) {
        Some(kind) => after_icon(
            &app.ui,
            addon_icon(kind, &change.display_name, false),
            &name,
        ),
        None => vec![Span::raw(name)],
    };
    name.insert(0, Span::raw(" "));
    name.insert(0, mark_of(app, change.event));
    let notes = notes_about(change, is_selected);

    let mut cells = Vec::new();
    if change.can_be_taken() {
        let picked = session.picked_files(change).count();
        let mut checkbox = Cell::words(0, CHECKBOX, checkbox(app, picked, change.files.len()));
        checkbox.target = Some(ClickTarget::Play(focus.clone()));
        cells.push(checkbox);
    }
    let unfolds = change.can_be_taken_file_by_file();
    let detail_width = width.saturating_sub(column + if unfolds { 2 } else { 0 });
    let name_x = NAME_OF_A_CHANGE - 2;
    cells.push(Cell::words(
        name_x,
        column.saturating_sub(name_x + 1),
        Line::from(name),
    ));
    let detail = Line::styled(detail_of(change), app.ui.colors.dim);
    cells.push(Cell::words(column, detail_width, detail));
    if unfolds {
        let sign = if session.shows_the_files_of(change) {
            Icon::Opened
        } else {
            Icon::Closed
        };
        let mut sign = Cell::words(
            width.saturating_sub(1),
            1,
            Line::styled(app.ui.icons().icon(sign), app.ui.colors.dim),
        );
        sign.target = Some(ClickTarget::Unfold(change.path.clone()));
        cells.push(sign);
    }
    if !notes.is_empty() {
        let lines: Vec<Line> = notes
            .into_iter()
            .map(|note| Line::styled(note, app.ui.colors.dim))
            .collect();
        let mut under = vec![Line::default()];
        under.extend(lines);
        cells.push(Cell::words(
            NAME_OF_A_CHANGE,
            width.saturating_sub(NAME_OF_A_CHANGE),
            under,
        ));
    }

    Part::Row {
        cells,
        target: change.can_be_taken().then_some(ClickTarget::Play(focus)),
        is_selected,
    }
}

fn file_row(
    app: &App,
    session: &PlaySession,
    change: &Change,
    file: &RelativePath,
    width: u16,
) -> Part {
    let focus = PlayFocus::File(file.clone());
    let inside = file
        .as_path()
        .strip_prefix(change.path.trim_end_matches('/'))
        .unwrap_or(file.as_path());
    let picked = usize::from(session.is_file_picked(change, file));
    let name_x = MOVED_IN + CHECKBOX + 1;

    Part::Row {
        cells: vec![
            Cell::words(MOVED_IN, CHECKBOX, checkbox(app, picked, 1)),
            Cell::words(
                name_x,
                width.saturating_sub(name_x),
                Line::raw(inside.display().to_string()),
            ),
        ],
        target: Some(ClickTarget::Play(focus.clone())),
        is_selected: session.selected() == Some(focus),
    }
}

pub(super) fn change_parts(app: &App, session: &PlaySession, width: u16) -> Vec<Part> {
    let changes = session.listed_changes();
    if changes.is_empty() {
        return Vec::new();
    }
    let widest_name = changes
        .iter()
        .map(|change| name_of_the_change(change).width() + usize::from(NAME_OF_A_CHANGE) + 2)
        .max()
        .unwrap_or(0);
    let widest_detail = changes
        .iter()
        .map(|change| detail_of(change).width())
        .max()
        .unwrap_or(0);
    let column = second_column(widest_name, widest_detail, width, CHANGE_DETAILS);
    let heading = match session.question {
        Some(Question::PlayUndoesChanges) => Line::raw("playing would undo these"),
        _ => Line::styled("changed", app.ui.colors.dim),
    };
    let mut parts = vec![Part::Gap, Part::line(width, heading)];

    for change in changes {
        parts.push(change_row(app, session, change, width, column));
        if session.shows_the_files_of(change) {
            parts.extend(
                change
                    .files
                    .iter()
                    .map(|file| file_row(app, session, change, file, width)),
            );
        }
    }

    parts
}
