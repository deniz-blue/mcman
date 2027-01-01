use std::time::SystemTime;

use mcman_ops::play::own_files::OwnFiles;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Game, PlayAction, PlayFocus, PlaySession},
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{
        controls::ButtonFace,
        counted,
        play::{
            changes::change_parts,
            chooser::{after_launcher_icon, version_and_loader},
            parts::{problem_rows, second_column, Cell, Part, PlayButton, SECOND_COLUMN},
        },
    },
};

fn running_for(started: SystemTime) -> String {
    let seconds = started.elapsed().unwrap_or_default().as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);

    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

fn instance_row(app: &App, session: &PlaySession, width: u16) -> Part {
    let instance = &session.played_in.instance;
    let column = second_column(instance.name.width() + 5, 9, width, SECOND_COLUMN);
    let mut name = after_launcher_icon(app, session.played_in.launcher.kind, &instance.name);
    if !session.played_in.fits_target {
        let made_for = format!("  {}", version_and_loader(instance));
        name.push(Span::styled(made_for, app.ui.colors.dim));
    }
    let status = column;
    let status_width = width.saturating_sub(status + 2);
    let mut cells = vec![Cell::words(0, column.saturating_sub(1), Line::from(name))];
    match &session.game {
        _ if session.is_busy() => cells.push(Cell::spinner(status)),
        Game::Running(game) => {
            let dot = match app.ui.icons() {
                IconSet::Plain => "*",
                _ => "●",
            };
            let line = Line::from(vec![
                Span::styled(dot, app.ui.colors.good),
                Span::raw(format!(" {}", running_for(game.started))),
            ]);
            cells.push(Cell::words(status, status_width, line));
        }
        _ => {}
    }
    let sign = Line::styled(app.ui.icons().icon(Icon::Next), app.ui.colors.dim);
    cells.push(Cell::words(width.saturating_sub(1), 1, sign));

    Part::Row {
        cells,
        target: Some(ClickTarget::Play(PlayFocus::Instance)),
        is_selected: session.selected() == Some(PlayFocus::Instance),
    }
}

fn label_of(app: &App, session: &PlaySession, action: PlayAction) -> String {
    match action {
        PlayAction::Launch => app.ui.glyphed("▶", "Launch"),
        PlayAction::Kill => app.ui.glyphed("■", "Kill"),
        PlayAction::Restart => "Restart".to_owned(),
        PlayAction::OpenFolder => "Open folder".to_owned(),
        PlayAction::Keep => "Keep them".to_owned(),
        PlayAction::Replace => "Replace them".to_owned(),
        PlayAction::Pull => format!("Pull {}", session.picked_count()),
        PlayAction::PlayAnyway => "Play anyway".to_owned(),
    }
}

fn buttons(app: &App, session: &PlaySession, actions: &[PlayAction]) -> Part {
    let selected = session.selected();
    let buttons = actions.iter().map(|&action| {
        let focus = PlayFocus::Action(action);
        let face = ButtonFace {
            is_selected: selected.as_ref() == Some(&focus),
            ..label_of(app, session, action).into()
        };

        PlayButton { face, focus }
    });

    Part::Buttons(buttons.collect())
}

fn of_its_own(own: &OwnFiles) -> String {
    let what = match (own.mods.len(), own.other.len()) {
        (mods, 0) => counted(mods, "mod"),
        (0, other) => counted(other, "file"),
        (mods, other) => format!(
            "{} and {}",
            counted(mods, "mod"),
            counted(other, "other file")
        ),
    };

    format!("{what} of its own")
}

fn own_files_parts(app: &App, session: &PlaySession, own: &OwnFiles, width: u16) -> Vec<Part> {
    let backup = Line::styled("replaced files go to mcman-backups/", app.ui.colors.dim);

    vec![
        Part::line(width, Line::raw(of_its_own(own))),
        Part::Gap,
        buttons(app, session, &PlayAction::ABOUT_OWN_FILES),
        Part::Gap,
        Part::line(width, backup),
    ]
}

fn backup_row(app: &App, session: &PlaySession, width: u16) -> Option<Part> {
    let backup = session.backup.as_ref()?;
    let shown = backup
        .strip_prefix(&session.played_in.instance.folder)
        .unwrap_or(backup);
    let label_width = 11;
    let sign = Line::styled(app.ui.icons().icon(Icon::Next), app.ui.colors.dim);

    Some(Part::Row {
        cells: vec![
            Cell::words(0, label_width, Line::styled("old files", app.ui.colors.dim)),
            Cell::words(
                label_width,
                width.saturating_sub(label_width + 2),
                Line::raw(shown.display().to_string()),
            ),
            Cell::words(width.saturating_sub(1), 1, sign),
        ],
        target: Some(ClickTarget::Play(PlayFocus::Backup)),
        is_selected: session.selected() == Some(PlayFocus::Backup),
    })
}

pub(super) fn session_parts(app: &App, session: &PlaySession, width: u16) -> Vec<Part> {
    let mut parts = vec![instance_row(app, session, width), Part::Gap];
    if let Some(own) = session.own_files_to_ask_about() {
        parts.extend(own_files_parts(app, session, own, width));

        return parts;
    }
    parts.push(buttons(app, session, &session.game_actions()));
    let mut problems: Vec<&String> = [&session.problem, &session.problem_listing_changes]
        .into_iter()
        .flatten()
        .collect();
    problems.dedup();
    for problem in problems {
        parts.push(Part::Gap);
        parts.extend(problem_rows(app, width, problem));
    }
    if let Some(backup) = backup_row(app, session, width) {
        parts.push(Part::Gap);
        parts.push(backup);
    }
    parts.extend(change_parts(app, session, width));

    let mut under = session.actions_under_the_changes();
    under.retain(|&action| action != PlayAction::Pull || !session.is_pulling);
    if session.is_pulling {
        parts.push(Part::Gap);
        parts.push(Part::waiting());
    }
    if !under.is_empty() {
        parts.push(Part::Gap);
        parts.push(buttons(app, session, &under));
    }

    parts
}
