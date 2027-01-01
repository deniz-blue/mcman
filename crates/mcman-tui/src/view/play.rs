use std::time::SystemTime;

use mcman_io::relative_path::RelativePath;
use mcman_mmc::{Instance, LauncherKind};
use mcman_model::addons::AddonKind;
use mcman_ops::{
    play::{own_files::OwnFiles, ListedInstance},
    pull::change::{Change, Event, PullAction},
};
use mcman_output::named_colors::CHANGED_MARK;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span, Text},
    widgets::{Paragraph, Wrap},
    Frame,
};
use tui_input::Input;
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{
        addon_named, holds_separate_files, App, ChoiceRow, Chooser, Game, PlayFocus, PlaySession,
        PlayView, Question,
    },
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{
        addon_icon, after_icon, below, bold,
        column::{self, Visible},
        controls::ButtonFace,
        spinner::Spinner,
        text_field, tinted,
    },
};

const PLAIN_SPINNER: [&str; 4] = ["-", "\\", "|", "/"];
const MILLISECONDS_A_FRAME: u128 = 80;
const SECOND_COLUMN: u16 = 26;
const CHANGE_DETAILS: u16 = 30;
const CHECKBOX: u16 = 3;
const NAME_OF_A_CHANGE: u16 = 6;
const MOVED_IN: u16 = 4;
const BUTTON_PADDING: u16 = 4;

enum Drawn {
    Words(Text<'static>),
    Spinner,
}

struct Cell {
    x: u16,
    width: u16,
    drawn: Drawn,
    target: Option<ClickTarget>,
}

struct PlayButton {
    label: String,
    focus: PlayFocus,
    is_selected: bool,
}

enum Part {
    Gap,
    Row {
        cells: Vec<Cell>,
        target: Option<ClickTarget>,
        is_selected: bool,
    },
    Buttons(Vec<PlayButton>),
    Prompt(Input),
}

fn cell(x: u16, width: u16, words: impl Into<Text<'static>>) -> Cell {
    Cell {
        x,
        width,
        drawn: Drawn::Words(words.into()),
        target: None,
    }
}

fn words(width: u16, line: Line<'static>) -> Part {
    Part::Row {
        cells: vec![cell(0, width, line)],
        target: None,
        is_selected: false,
    }
}

fn problem_rows(app: &App, width: u16, problem: &str) -> Vec<Part> {
    problem
        .lines()
        .map(|line| words(width, Line::styled(line.to_owned(), app.ui.colors.bad)))
        .collect()
}

fn wrapped_keeping_indent(text: Text<'static>) -> Paragraph<'static> {
    Paragraph::new(text).wrap(Wrap { trim: false })
}

fn rows_taken(paragraph: &Paragraph, width: u16) -> u16 {
    u16::try_from(paragraph.line_count(width.max(1)))
        .unwrap_or(u16::MAX)
        .max(1)
}

fn second_column(widest_left: usize, widest_right: usize, width: u16, preferred: u16) -> u16 {
    let after_left = u16::try_from(widest_left).unwrap_or(u16::MAX);
    let before_right = width.saturating_sub(u16::try_from(widest_right).unwrap_or(u16::MAX));

    after_left
        .saturating_add(2)
        .max(preferred)
        .min(before_right)
        .max(width / 2)
}

fn after_launcher_icon(app: &App, kind: LauncherKind, name: &str) -> Vec<Span<'static>> {
    match kind {
        LauncherKind::Prism | LauncherKind::PrismFlatpak => {
            after_icon(&app.ui, Icon::PrismLauncher, name)
        }
    }
}

fn title_of(kind: LauncherKind) -> &'static str {
    match kind {
        LauncherKind::Prism => "Prism",
        LauncherKind::PrismFlatpak => "Prism (Flatpak)",
    }
}

fn version_and_loader(instance: &Instance) -> String {
    let loader = instance.loader.as_ref().map(|loader| loader.loader.title());
    let minecraft = instance.minecraft.as_deref();

    [minecraft, loader]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("  ")
}

fn choice_cells(
    app: &App,
    chooser: &Chooser,
    row: ChoiceRow,
    width: u16,
    column: u16,
) -> Vec<Cell> {
    let dim = app.ui.colors.dim;
    let two = |left: Line<'static>, right: String| {
        vec![
            cell(0, column.saturating_sub(1), left),
            cell(
                column,
                width.saturating_sub(column),
                Line::styled(right, dim),
            ),
        ]
    };
    match row {
        ChoiceRow::New => {
            let left = Line::from(after_icon(&app.ui, Icon::Add, "New instance"));

            two(left, chooser.listing.target.project_name.clone())
        }
        ChoiceRow::Launcher(kind) => vec![cell(0, width, Line::styled(title_of(kind), dim))],
        ChoiceRow::Instance(index) => {
            let listed = &chooser.listing.instances[index];
            let mut name = after_launcher_icon(app, listed.launcher.kind, &listed.instance.name);
            if listed.is_picked {
                let mark = match app.ui.icons() {
                    IconSet::Plain => " *",
                    _ => " •",
                };
                name.push(Span::styled(mark, app.ui.colors.good));
            }

            two(Line::from(name), version_and_loader(&listed.instance))
        }
        ChoiceRow::OtherVersions(count) => {
            let mut cells = two(Line::styled("other versions", dim), count.to_string());
            cells[1].width = cells[1].width.saturating_sub(2);
            let sign = Line::styled(app.ui.icons().icon(Icon::Closed), dim);
            cells.push(cell(width.saturating_sub(1), 1, sign));

            cells
        }
    }
}

fn chooser_parts(app: &App, chooser: &Chooser, width: u16) -> Vec<Part> {
    let prompt = match chooser.filter.value() {
        "" => words(width, Line::styled("play in", app.ui.colors.dim)),
        _ => Part::Prompt(chooser.filter.clone()),
    };
    let widest = |measure: fn(&ListedInstance) -> usize, least: usize| {
        chooser
            .listing
            .instances
            .iter()
            .map(measure)
            .max()
            .unwrap_or(0)
            .max(least)
    };
    let widest_name = widest(
        |listed| listed.instance.name.width() + 5,
        "New instance".len() + 3,
    );
    let widest_version = widest(
        |listed| version_and_loader(&listed.instance).width(),
        chooser.listing.target.project_name.width(),
    );
    let column = second_column(widest_name, widest_version, width, SECOND_COLUMN);
    let mut parts = vec![prompt, Part::Gap];
    let mut at = 0;

    for row in chooser.rows() {
        let index = row.is_selectable().then_some(at);
        at += usize::from(index.is_some());
        if matches!(row, ChoiceRow::Launcher(_) | ChoiceRow::OtherVersions(_)) {
            parts.push(Part::Gap);
        }
        parts.push(Part::Row {
            cells: choice_cells(app, chooser, row, width, column),
            target: index.map(ClickTarget::Choice),
            is_selected: index == Some(chooser.selected),
        });
        if row == ChoiceRow::New && chooser.listing.instances.is_empty() {
            break;
        }
    }

    parts
}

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
    let mut cells = vec![cell(0, column.saturating_sub(1), Line::from(name))];
    match &session.game {
        _ if session.is_busy() => cells.push(Cell {
            x: status,
            width: 1,
            drawn: Drawn::Spinner,
            target: None,
        }),
        Game::Running(game) => {
            let dot = match app.ui.icons() {
                IconSet::Plain => "*",
                _ => "●",
            };
            let line = Line::from(vec![
                Span::styled(dot, app.ui.colors.good),
                Span::raw(format!(" {}", running_for(game.started))),
            ]);
            cells.push(cell(status, status_width, line));
        }
        _ => {}
    }
    let sign = Line::styled(app.ui.icons().icon(Icon::Next), app.ui.colors.dim);
    cells.push(cell(width.saturating_sub(1), 1, sign));

    Part::Row {
        cells,
        target: Some(ClickTarget::Play(PlayFocus::Instance)),
        is_selected: session.selected() == Some(PlayFocus::Instance),
    }
}

fn buttons(session: &PlaySession, focuses: &[(PlayFocus, String)]) -> Part {
    let selected = session.selected();
    let buttons = focuses.iter().map(|(focus, label)| PlayButton {
        label: label.clone(),
        focus: focus.clone(),
        is_selected: selected.as_ref() == Some(focus),
    });

    Part::Buttons(buttons.collect())
}

fn counted(count: usize, one: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    }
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
    let answers = [
        (PlayFocus::Keep, "Keep them".to_owned()),
        (PlayFocus::Replace, "Replace them".to_owned()),
    ];
    let backup = Line::styled("replaced files go to mcman-backups/", app.ui.colors.dim);

    vec![
        words(width, Line::raw(of_its_own(own))),
        Part::Gap,
        buttons(session, &answers),
        Part::Gap,
        words(width, backup),
    ]
}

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
            Some(added.source.kind())
        }
        PullAction::SetVersion { entry, .. } | PullAction::Remove { entry, .. } => {
            addon_named(&app.pack.entries, &entry.name)?.addon_kind()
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
        (Event::Disabled, ..) => "disabled".to_owned(),
        (Event::Renamed, ..) => "renamed".to_owned(),
        (_, Some(version), _) => version.clone(),
        (_, None, Some(lines)) => counted(lines, "line"),
        (Event::Changed, None, None) => "changed".to_owned(),
        (Event::Added | Event::NewVersion, None, None) => String::new(),
    }
}

fn name_of_the_change(change: &Change) -> String {
    if change.files.len() > 1 && change.path.ends_with('/') {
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
        let mut checkbox = cell(0, CHECKBOX, checkbox(app, picked, change.files.len()));
        checkbox.target = Some(ClickTarget::Play(focus.clone()));
        cells.push(checkbox);
    }
    let unfolds = holds_separate_files(change);
    let detail_width = width.saturating_sub(column + if unfolds { 2 } else { 0 });
    let name_x = NAME_OF_A_CHANGE - 2;
    cells.push(cell(
        name_x,
        column.saturating_sub(name_x + 1),
        Line::from(name),
    ));
    let detail = Line::styled(detail_of(change), app.ui.colors.dim);
    cells.push(cell(column, detail_width, detail));
    if unfolds {
        let sign = if session.unfolded.contains(&change.path) {
            Icon::Opened
        } else {
            Icon::Closed
        };
        let mut sign = cell(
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
        cells.push(cell(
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
            cell(MOVED_IN, CHECKBOX, checkbox(app, picked, 1)),
            cell(
                name_x,
                width.saturating_sub(name_x),
                Line::raw(inside.display().to_string()),
            ),
        ],
        target: Some(ClickTarget::Play(focus.clone())),
        is_selected: session.selected() == Some(focus),
    }
}

fn change_parts(app: &App, session: &PlaySession, width: u16) -> Vec<Part> {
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
    let mut parts = vec![Part::Gap, words(width, heading)];

    for change in changes {
        parts.push(change_row(app, session, change, width, column));
        if holds_separate_files(change) && session.unfolded.contains(&change.path) {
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

fn backup_row(app: &App, session: &PlaySession, width: u16) -> Option<Part> {
    let backup = session.backup.as_ref()?;
    let shown = backup
        .strip_prefix(&session.played_in.instance.folder)
        .unwrap_or(backup);
    let label_width = 11;
    let sign = Line::styled(app.ui.icons().icon(Icon::Next), app.ui.colors.dim);

    Some(Part::Row {
        cells: vec![
            cell(0, label_width, Line::styled("old files", app.ui.colors.dim)),
            cell(
                label_width,
                width.saturating_sub(label_width + 2),
                Line::raw(shown.display().to_string()),
            ),
            cell(width.saturating_sub(1), 1, sign),
        ],
        target: Some(ClickTarget::Play(PlayFocus::Backup)),
        is_selected: session.selected() == Some(PlayFocus::Backup),
    })
}

fn launch_buttons(app: &App, session: &PlaySession) -> Part {
    let focuses: Vec<(PlayFocus, String)> = session
        .focus_rows()
        .get(1)
        .into_iter()
        .flatten()
        .map(|focus| {
            let label = match focus {
                PlayFocus::Launch => app.ui.glyphed("▶", "Launch"),
                PlayFocus::Kill => app.ui.glyphed("■", "Kill"),
                PlayFocus::Restart => "Restart".to_owned(),
                _ => "Open folder".to_owned(),
            };

            (focus.clone(), label)
        })
        .collect();

    buttons(session, &focuses)
}

fn session_parts(app: &App, session: &PlaySession, width: u16) -> Vec<Part> {
    let mut parts = vec![instance_row(app, session, width), Part::Gap];
    if let Some(Question::OwnFiles(own)) = &session.question {
        if !session.is_building {
            parts.extend(own_files_parts(app, session, own, width));
            return parts;
        }
    }
    parts.push(launch_buttons(app, session));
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

    let mut under = Vec::new();
    let count = session.picked_count();
    if count > 0 && !session.is_pulling {
        under.push((PlayFocus::Pull, format!("Pull {count}")));
    }
    if matches!(session.question, Some(Question::PlayUndoesChanges)) && !session.is_building {
        under.push((PlayFocus::PlayAnyway, "Play anyway".to_owned()));
    }
    if session.is_pulling {
        parts.push(Part::Gap);
        parts.push(Part::Row {
            cells: vec![Cell {
                x: 0,
                width: 1,
                drawn: Drawn::Spinner,
                target: None,
            }],
            target: None,
            is_selected: false,
        });
    }
    if !under.is_empty() {
        parts.push(Part::Gap);
        parts.push(buttons(session, &under));
    }

    parts
}

fn waiting() -> Part {
    Part::Row {
        cells: vec![Cell {
            x: 0,
            width: 1,
            drawn: Drawn::Spinner,
            target: None,
        }],
        target: None,
        is_selected: false,
    }
}

fn spinner(app: &App) -> Spinner<'static> {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let tick = (since.as_millis() / MILLISECONDS_A_FRAME) as usize;
    let spinner = Spinner::new(tick).style(app.ui.colors.accent);

    match app.ui.icons() {
        IconSet::Plain => spinner.frames(&PLAIN_SPINNER),
        _ => spinner,
    }
}

fn button_places(buttons: &[PlayButton], width: u16) -> Vec<(u16, u16)> {
    let (mut x, mut y) = (0, 0);

    buttons
        .iter()
        .map(|button| {
            let wide = button.label.width() as u16 + BUTTON_PADDING;
            if x > 0 && x + wide > width {
                (x, y) = (0, y + 2);
            }
            let place = (x, y);
            x += wide + 2;

            place
        })
        .collect()
}

fn height_of(part: &Part, width: u16) -> u16 {
    match part {
        Part::Gap | Part::Prompt(_) => 1,
        Part::Buttons(buttons) => button_places(buttons, width)
            .last()
            .map_or(0, |(_, y)| y + 1),
        Part::Row { cells, .. } => cells
            .iter()
            .map(|cell| match &cell.drawn {
                Drawn::Words(text) => rows_taken(&wrapped_keeping_indent(text.clone()), cell.width),
                Drawn::Spinner => 1,
            })
            .max()
            .unwrap_or(1),
    }
}

fn holds_the_selection(part: &Part) -> bool {
    match part {
        Part::Row { is_selected, .. } => *is_selected,
        Part::Buttons(buttons) => buttons.iter().any(|button| button.is_selected),
        Part::Gap | Part::Prompt(_) => false,
    }
}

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
    for (one, (x, y)) in buttons.into_iter().zip(places) {
        let Some(y) = y.checked_sub(skipped) else {
            continue;
        };
        let at = Rect {
            x: place.x + x,
            y: place.y + y,
            width: place.width.saturating_sub(x),
            height: 1,
        }
        .intersection(area);
        if at.is_empty() {
            continue;
        }
        let target = Some(ClickTarget::Play(one.focus));
        let face = ButtonFace {
            is_selected: one.is_selected,
            ..one.label.clone().into()
        };
        face.draw(&mut app.ui, frame, at, target);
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
                frame.render_widget(spinner(app), Rect { height: 1, ..at });
            }
        }
        if let Some(target) = cell.target {
            app.ui.drawn.hits.add(Rect { height: 1, ..at }, target);
        }
    }
}

fn draw_part(frame: &mut Frame, area: Rect, app: &mut App, part: Part, visible: Visible) {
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
            let hovered = target.is_some()
                && app
                    .ui
                    .mouse
                    .at
                    .is_some_and(|pointer| place.contains(pointer));
            match (is_selected, hovered) {
                (true, _) => frame.buffer_mut().set_style(place, app.ui.colors.selected),
                (_, true) => frame.buffer_mut().set_style(place, app.ui.colors.hover),
                _ => {}
            }
            if let Some(target) = target {
                app.ui.drawn.hits.add(place, target);
            }
            draw_cells(frame, app, cells, visible);
        }
    }
}

fn draw_title(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(entry) = app.play_target_entry() else {
        return;
    };
    let line = Line::from(after_icon(&app.ui, Icon::Target, &entry.name));
    let style = tinted(&app.ui, Icon::Target);
    let mut line = line.style(bold());
    if let Some(mark) = line
        .spans
        .first_mut()
        .filter(|_| app.ui.icons().has_pictures())
    {
        mark.style = style;
    }
    let inside = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        height: 1,
        ..area
    };
    frame.render_widget(line, inside.intersection(area));
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App, has_title: bool) {
    let area = if has_title {
        draw_title(frame, area, app);
        below(area, 1)
    } else {
        area
    };
    let width = area.width.saturating_sub(2);
    let Some(page) = app.play_page() else {
        return;
    };
    let mut parts = match &page.view {
        PlayView::Listing => vec![waiting()],
        PlayView::Unavailable(problem) => problem_rows(app, width, problem),
        PlayView::Choosing(chooser) => chooser_parts(app, chooser, width),
        PlayView::Playing(session) => session_parts(app, session, width),
    };
    if has_title && !matches!(page.view, PlayView::Choosing(_)) {
        parts.insert(0, Part::Gap);
    }

    let heights: Vec<u16> = parts.iter().map(|part| height_of(part, width)).collect();
    let selected_ends_at = parts
        .iter()
        .zip(&heights)
        .scan(0u16, |y, (part, height)| {
            *y = y.saturating_add(*height);
            Some((holds_the_selection(part), *y))
        })
        .find_map(|(is_selected, end)| is_selected.then_some(end))
        .unwrap_or(0);
    let follows_selection = selected_ends_at.saturating_sub(area.height);
    let total = heights
        .iter()
        .fold(0u16, |total, height| total.saturating_add(*height));
    let furthest = total.saturating_sub(area.height);
    let Some(page) = app.play_page_mut() else {
        return;
    };
    page.scrolled_past_selection = page
        .scrolled_past_selection
        .min(furthest.saturating_sub(follows_selection));
    let scroll = follows_selection + page.scrolled_past_selection;
    let mut y = 0u16;

    for (part, height) in parts.into_iter().zip(heights) {
        let block = Rect {
            x: 0,
            y,
            width: area.width,
            height,
        };
        if let Some(visible) = column::visible_part(area, block, scroll) {
            draw_part(frame, area, app, part, visible);
        }
        y = y.saturating_add(height);
    }
}
