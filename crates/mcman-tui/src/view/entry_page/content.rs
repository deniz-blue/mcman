use mcman_edit::{Entry, EntryField, FieldKind};
use mcman_model::addons::AddonMeta;
use mcman_types::Side;
use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::{
    app::{
        commands::{UserCommand, BUILD, DELETE, MOVE, PLAY, SAVE_AS, UPDATE},
        contents_summary, version_is_picked_from_a_list, yes_or_no, App, PageRow,
        OVERWRITE_PROPERTY,
    },
    icons::Icon,
    view::{
        after_icon,
        controls::{underlining, ButtonFace},
        minecraft_mark,
        tree::{addon_icon, contents_of, known_version, source_value, written_or_dim},
    },
};

pub(super) struct FieldShown {
    pub label: String,
    pub value: Line<'static>,
    pub picks: bool,
}

fn dim_unless_written(app: &App, word: &str, is_written: bool) -> Line<'static> {
    written_or_dim(app, is_written.then(|| word.to_owned()), word)
}

fn side_value(app: &App, entry: &Entry, is_written: bool) -> Line<'static> {
    let side = Entry::effective_side(&app.pack.entries, &entry.id);

    dim_unless_written(app, side.unwrap_or(Side::Both).name(), is_written)
}

fn overwrite_value(app: &App, entry: &Entry, is_written: bool) -> Line<'static> {
    let overwrites = Entry::effective_overwrite(&app.pack.entries, &entry.id);

    dim_unless_written(app, yes_or_no(overwrites.unwrap_or(true)), is_written)
}

fn label_of<'a>(entry: &Entry, field: &'a EntryField) -> &'a str {
    let label = field.name.trim_start_matches("meta:");
    let after_the_node = label
        .strip_prefix(entry.node_name())
        .and_then(|rest| rest.strip_prefix(' '));

    after_the_node.unwrap_or(label)
}

fn value_of(app: &App, entry: &Entry, field: &EntryField) -> Line<'static> {
    let is_written = field.value.is_some();

    match field.name.as_str() {
        AddonMeta::SIDE_PROPERTY => side_value(app, entry, is_written),
        OVERWRITE_PROPERTY => overwrite_value(app, entry, is_written),
        _ => {
            let unwritten = field.default.as_deref().unwrap_or("not set");

            written_or_dim(app, field.value.clone(), unwritten)
        }
    }
}

fn version_of(app: &App, entry: &Entry) -> Line<'static> {
    let latest = || {
        let word = Span::styled("latest", app.ui.colors.dim);

        entry.follows_latest().then_some(word)
    };

    known_version(app, entry)
        .or_else(latest)
        .map(Line::from)
        .unwrap_or_default()
}

pub(super) fn field_of(app: &App, entry: &Entry, row: &PageRow) -> Option<FieldShown> {
    let shown = |label: &str, value: Line<'static>, picks: bool| FieldShown {
        label: label.to_owned(),
        value,
        picks,
    };

    Some(match row {
        PageRow::Version(field) => shown(
            field,
            version_of(app, entry),
            version_is_picked_from_a_list(entry),
        ),
        PageRow::Side => {
            let value = side_value(app, entry, entry.meta.side.is_some());

            shown("side", value, true)
        }
        PageRow::Field(field) => {
            let has_a_list = !matches!(field.kind, FieldKind::Text | FieldKind::Number)
                || [AddonMeta::SIDE_PROPERTY, OVERWRITE_PROPERTY].contains(&field.name.as_str());

            shown(
                label_of(entry, field),
                value_of(app, entry, field),
                has_a_list,
            )
        }
        _ => return None,
    })
}

pub(super) fn button_of(app: &App, entry: &Entry, row: &PageRow) -> Option<ButtonFace> {
    let lettered = |words: &str, command: &UserCommand| {
        Line::from(underlining(words, command.letter(), Style::new()))
    };

    Some(match row {
        PageRow::Update(version) => lettered(&format!("update to {version}"), &UPDATE).into(),
        PageRow::UpdateAll(count) => lettered(&format!("update all ({count})"), &UPDATE).into(),
        PageRow::SaveAs => lettered("Save as", &SAVE_AS).into(),
        PageRow::Play => lettered(&app.ui.glyphed("▶", "Play and edit"), &PLAY).into(),
        PageRow::Build => lettered("Build", &BUILD).into(),
        PageRow::OpenInEditor => Line::raw("open in editor").into(),
        PageRow::Move => lettered("Move", &MOVE).into(),
        PageRow::Remove => {
            let mut words = lettered("Delete", &DELETE);
            for span in &mut words.spans {
                span.style = span.style.patch(app.ui.colors.bad);
            }
            if let Some(inside) = contents_summary(entry) {
                words.push_span(Span::styled(format!(" with {inside}"), app.ui.colors.dim));
            }

            ButtonFace {
                is_dangerous: true,
                ..words.into()
            }
        }
        _ => return None,
    })
}

pub(super) fn fact_of(
    app: &App,
    entry: &Entry,
    row: &PageRow,
) -> Option<(Line<'static>, Line<'static>)> {
    let (label, mut value) = match row {
        PageRow::Source { kind, .. } => {
            let value = source_value(&app.ui, *kind, &entry.name, app.tree.is_open(entry));

            ("", value)
        }
        PageRow::From(written) => {
            let written = if entry.is_copied_folder() {
                contents_of(written)
            } else {
                written.clone()
            };
            let kind = entry.addon_kind()?;
            let value = if app.ui.icons().has_pictures() {
                let icon = addon_icon(kind, &entry.name, app.tree.is_open(entry));

                Line::from(after_icon(&app.ui, icon, &written))
            } else {
                Line::raw(written)
            };

            ("", value)
        }
        PageRow::Info(label @ "minecraft", value) => {
            let mut spans = minecraft_mark(&app.ui);
            spans.push(Span::raw(value.clone()));

            (*label, Line::from(spans))
        }
        PageRow::Info(label, value) => (*label, Line::raw(value.clone())),
        _ => return None,
    };
    if row.is_selectable(entry) {
        let opens = app.ui.icons().icon(Icon::Next);
        value.push_span(Span::styled(format!(" {opens}"), app.ui.colors.dim));
    }

    Some((Line::from(Span::styled(label, app.ui.colors.dim)), value))
}
