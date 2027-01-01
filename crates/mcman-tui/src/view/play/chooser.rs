use mcman_mmc::{Instance, LauncherKind};
use mcman_ops::play::ListedInstance;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, ChoiceRow, Chooser},
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{
        after_icon,
        play::parts::{second_column, Cell, Part, SECOND_COLUMN},
    },
};

pub(super) fn after_launcher_icon(app: &App, kind: LauncherKind, name: &str) -> Vec<Span<'static>> {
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

pub(super) fn version_and_loader(instance: &Instance) -> String {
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
            Cell::words(0, column.saturating_sub(1), left),
            Cell::words(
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
        ChoiceRow::Launcher(kind) => vec![Cell::words(0, width, Line::styled(title_of(kind), dim))],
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
            cells.push(Cell::words(width.saturating_sub(1), 1, sign));

            cells
        }
    }
}

pub(super) fn chooser_parts(app: &App, chooser: &Chooser, width: u16) -> Vec<Part> {
    let prompt = match chooser.filter.value() {
        "" => Part::line(width, Line::styled("play in", app.ui.colors.dim)),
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
