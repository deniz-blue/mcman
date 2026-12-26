use mcman_edit::{Entry, EntryKind, Field, FieldKind};
use mcman_model::addons::AddonMeta;
use mcman_types::Side;
use ratatui::{
    layout::{Position, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Clear, Paragraph, Wrap},
    Frame,
};

use crate::{
    app::{
        commands::{UserCommand, BUILD, DELETE, MOVE, PLAY, SAVE_AS, UPDATE},
        contents_summary, entries_by_id, yes_or_no, App, PageRow, OVERWRITE_PROPERTY,
    },
    hits::Target,
    icons::{Icon, IconSet},
    view::{
        after_icon, breaking_after_slashes,
        controls::{
            button, field, field_width, inside_a_field, underlining, ButtonFace, BUTTON_PADDING,
            IN_A_BOX,
        },
        minecraft_mark,
        tree::{
            self, addon_icon, contents_of, known_version, source_value, Listed, BEFORE_A_VERSION,
        },
        tree_layout::draw_art,
    },
};

const WIDEST: u16 = 100;
const EDGE: u16 = 1;
const AFTER_A_LABEL: u16 = 3;
const BETWEEN_BUTTONS: u16 = 1;

struct FieldShown {
    label: String,
    value: Line<'static>,
    picks: bool,
}

enum Content {
    Problem(Paragraph<'static>),
    Field {
        label: String,
        value: Paragraph<'static>,
        box_x: u16,
        box_width: u16,
        picks: bool,
    },
    Button(ButtonFace),
    Heading(String),
    Listed {
        row: Listed,
        version_at: (u16, u16),
    },
    Fact {
        label: Line<'static>,
        value: Paragraph<'static>,
        value_x: u16,
    },
}

struct Placed {
    area: Rect,
    content: Content,
    index: Option<usize>,
}

fn columns(width: usize) -> u16 {
    u16::try_from(width).unwrap_or(u16::MAX)
}

fn wrapped(line: Line<'static>) -> Paragraph<'static> {
    Paragraph::new(breaking_after_slashes(line)).wrap(Wrap { trim: true })
}

fn lines_of(text: &Paragraph, width: u16) -> u16 {
    columns(text.line_count(width).max(1))
}

fn side_of(entry: &Entry) -> &'static str {
    let side = entry.side.own.or(entry.side.inherited);

    side.unwrap_or(Side::Both).name()
}

fn overwrite_of(entry: &Entry) -> &'static str {
    let overwrites = entry.overwrite.own.or(entry.overwrite.inherited);

    yes_or_no(overwrites.unwrap_or(true))
}

fn written_or_dim(app: &App, text: &str, is_written: bool) -> Line<'static> {
    match is_written {
        true => Line::raw(text.to_owned()),
        false => Line::styled(text.to_owned(), app.colors.dim),
    }
}

fn label_of<'a>(entry: &Entry, field: &'a Field) -> &'a str {
    let label = field.name.trim_start_matches("meta:");
    let after_the_node = label
        .strip_prefix(entry.node)
        .and_then(|rest| rest.strip_prefix(' '));

    after_the_node.unwrap_or(label)
}

fn value_of(app: &App, entry: &Entry, field: &Field) -> Line<'static> {
    let is_written = field.value.is_some();

    match field.name.as_str() {
        AddonMeta::SIDE_PROPERTY => written_or_dim(app, side_of(entry), is_written),
        OVERWRITE_PROPERTY => written_or_dim(app, overwrite_of(entry), is_written),
        _ => match (&field.value, &field.default) {
            (Some(value), _) => written_or_dim(app, value, true),
            (None, Some(default)) => written_or_dim(app, default, false),
            (None, None) => written_or_dim(app, "not set", false),
        },
    }
}

fn version_of(app: &App, entry: &Entry) -> Line<'static> {
    let latest = || {
        let word = Span::styled("latest", app.colors.dim);

        entry.follows_latest.then_some(word)
    };

    known_version(app, entry)
        .or_else(latest)
        .map(Line::from)
        .unwrap_or_default()
}

fn field_of(app: &App, entry: &Entry, row: &PageRow) -> Option<FieldShown> {
    let shown = |label: &str, value: Line<'static>, picks: bool| FieldShown {
        label: label.to_owned(),
        value,
        picks,
    };

    Some(match row {
        PageRow::Version(field) => shown(
            field,
            version_of(app, entry),
            app.version_is_picked_from_a_list(entry),
        ),
        PageRow::Side => {
            let is_written = entry.side.own.is_some();

            shown(
                "side",
                written_or_dim(app, side_of(entry), is_written),
                true,
            )
        }
        PageRow::Overwrite => {
            let is_written = entry.overwrite.own.is_some();
            let value = written_or_dim(app, overwrite_of(entry), is_written);

            shown("overwrite", value, true)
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

fn button_of(app: &App, entry: &Entry, row: &PageRow) -> Option<ButtonFace> {
    let lettered = |words: &str, command: &UserCommand| {
        Line::from(underlining(words, command.letter(), Style::new()))
    };

    Some(match row {
        PageRow::Update(version) => lettered(&format!("update to {version}"), &UPDATE).into(),
        PageRow::UpdateAll(count) => lettered(&format!("update all ({count})"), &UPDATE).into(),
        PageRow::SaveAs => lettered("Save as", &SAVE_AS).into(),
        PageRow::Play => lettered(&app.glyphed("▶", "Play and edit"), &PLAY).into(),
        PageRow::Build => lettered("Build", &BUILD).into(),
        PageRow::OpenInEditor => Line::raw("open in editor").into(),
        PageRow::Move => lettered("Move", &MOVE).into(),
        PageRow::Remove => {
            let mut words = lettered("Delete", &DELETE);
            for span in &mut words.spans {
                span.style = span.style.patch(app.colors.bad);
            }
            if let Some(inside) = contents_summary(entry) {
                words.push_span(Span::styled(format!(" with {inside}"), app.colors.dim));
            }

            ButtonFace {
                words,
                is_dangerous: true,
            }
        }
        _ => return None,
    })
}

fn fact_of(app: &App, entry: &Entry, row: &PageRow) -> Option<(Line<'static>, Line<'static>)> {
    let (label, mut value) = match row {
        PageRow::Source { kind, .. } => {
            let value = source_value(app, *kind, &entry.name, app.is_open(entry));

            ("", value)
        }
        PageRow::From(written) => {
            let written = match entry.kind {
                EntryKind::CopiedFolder => contents_of(written),
                _ => written.clone(),
            };
            let kind = entry.addon_kind()?;
            let value = match app.icons().has_pictures() {
                true => {
                    let icon = addon_icon(kind, &entry.name, app.is_open(entry));

                    Line::from(after_icon(app, icon, &written))
                }
                false => Line::raw(written),
            };

            ("", value)
        }
        PageRow::Info(label @ "minecraft", value) => {
            let mut spans = minecraft_mark(app);
            spans.push(Span::raw(value.clone()));

            (*label, Line::from(spans))
        }
        PageRow::Info(label, value) => (*label, Line::raw(value.clone())),
        _ => return None,
    };
    if row.is_selectable(entry) {
        let opens = app.icons().icon(Icon::Next);
        value.push_span(Span::styled(format!(" {opens}"), app.colors.dim));
    }

    Some((Line::from(Span::styled(label, app.colors.dim)), value))
}

struct Widths {
    box_x: u16,
    box_width: u16,
    fact_values_x: u16,
}

impl Widths {
    fn of(app: &App, entry: &Entry, rows: &[PageRow], width: u16, fills: bool) -> Self {
        let fields: Vec<FieldShown> = rows
            .iter()
            .filter_map(|row| field_of(app, entry, row))
            .collect();
        let widest =
            |of: &dyn Fn(&FieldShown) -> usize| columns(fields.iter().map(of).max().unwrap_or(0));
        let box_x = EDGE + widest(&|field| Line::raw(field.label.as_str()).width()) + AFTER_A_LABEL;
        let room = width.saturating_sub(box_x + EDGE);
        let widest_value = usize::from(widest(&|field| field.value.width()));
        let box_width = match fills {
            true => room,
            false => field_width(widest_value, room),
        };
        let fact_labels = rows
            .iter()
            .filter_map(|row| match row {
                PageRow::Info(label, _) => Some(columns(label.len()) + AFTER_A_LABEL),
                _ => None,
            })
            .max();

        Self {
            box_x,
            box_width: box_width.max(IN_A_BOX + 1),
            fact_values_x: EDGE + fact_labels.unwrap_or(0),
        }
    }
}

fn lay_out(app: &App, entry: &Entry, rows: &[PageRow], width: u16, fills: bool) -> Vec<Placed> {
    let by_id = entries_by_id(&app.entries);
    let reached: Vec<&Entry> = rows
        .iter()
        .filter_map(|row| match row {
            PageRow::Listed(id) => by_id.get(id).copied(),
            _ => None,
        })
        .collect();
    let listed = tree::listed(app, &reached, width.saturating_sub(EDGE * 2));
    let widths = Widths::of(app, entry, rows, width, fills);
    let mut listed = listed.into_iter();
    let mut placed = Vec::with_capacity(rows.len());
    let (mut y, mut button_x, mut selectable) = (0, EDGE, 0);
    let mut buttons_height = 0;
    let mut previous: Option<&PageRow> = None;

    for row in rows {
        let is_button = row.is_a_button();
        let follows_a_button = previous.is_some_and(PageRow::is_a_button);
        if follows_a_button && !is_button {
            y += buttons_height;
        }
        let starts_a_block = match row {
            PageRow::Heading(_) => true,
            PageRow::Problem(_) => false,
            _ if is_button => !follows_a_button,
            _ => matches!(previous, Some(PageRow::Problem(_))),
        };
        if starts_a_block && y > 0 {
            y += 1;
        }
        previous = Some(row);
        let across = Rect::new(0, y, width, 1);
        let (area, content) = if let Some(field) = field_of(app, entry, row) {
            let value = wrapped(field.value);
            let height = lines_of(&value, widths.box_width - IN_A_BOX);
            let content = Content::Field {
                label: field.label,
                value,
                box_x: widths.box_x,
                box_width: widths.box_width,
                picks: field.picks,
            };

            (Rect { height, ..across }, content)
        } else if let Some(face) = button_of(app, entry, row) {
            let natural = columns(face.words.width()) + BUTTON_PADDING * 2;
            let wide = natural.min(width.saturating_sub(EDGE));
            let inside = wide.saturating_sub(BUTTON_PADDING * 2);
            let height = lines_of(&wrapped(face.words.clone()), inside);
            if follows_a_button && button_x + wide > width {
                y += buttons_height + 1;
                button_x = EDGE;
                buttons_height = 0;
            } else if !follows_a_button {
                button_x = EDGE;
                buttons_height = 0;
            }
            buttons_height = buttons_height.max(height);
            let area = Rect::new(button_x, y, wide, height);
            button_x += wide + BETWEEN_BUTTONS;

            (area, Content::Button(face))
        } else if let Some((label, value)) = fact_of(app, entry, row) {
            let value_x = match label.width() {
                0 => EDGE,
                _ => widths.fact_values_x,
            };
            let value = wrapped(value);
            let height = lines_of(&value, width.saturating_sub(value_x));
            let content = Content::Fact {
                label,
                value,
                value_x,
            };

            (Rect { height, ..across }, content)
        } else {
            match row {
                PageRow::Problem(problem) => {
                    let text = wrapped(Line::styled(problem.clone(), app.colors.bad));
                    let height = lines_of(&text, width.saturating_sub(EDGE * 2));
                    let area = Rect::new(EDGE, y, width.saturating_sub(EDGE * 2), height);

                    (area, Content::Problem(text))
                }
                PageRow::Heading(heading) => (across, Content::Heading(heading.clone())),
                PageRow::Listed(_) => {
                    let Some(row) = listed.next() else {
                        continue;
                    };
                    let version_width = columns(row.version.width());
                    let lines = columns(row.lines.len()).max(1);
                    let end = row.lines.first().map_or(0, Line::width);
                    let after_the_name = EDGE + columns(end) + BEFORE_A_VERSION;
                    let at_the_edge = width.saturating_sub(EDGE + version_width);
                    let version_at = match version_width == 0 || after_the_name <= at_the_edge {
                        true => (at_the_edge, 0),
                        false => (EDGE + row.indent, lines),
                    };
                    let height = lines.max(version_at.1 + 1);
                    let content = Content::Listed { row, version_at };

                    (Rect { height, ..across }, content)
                }
                _ => continue,
            }
        };
        let index = row.is_selectable(entry).then_some(selectable);
        selectable += usize::from(index.is_some());
        if !is_button {
            y += area.height;
        }
        placed.push(Placed {
            area,
            content,
            index,
        });
    }

    placed
}

fn scrolled_to_show(placed: &[Placed], selected: usize, height: u16, kept: u16) -> u16 {
    let Some(at) = placed.iter().position(|item| item.index == Some(selected)) else {
        return 0;
    };
    let introduced_at = placed[..at]
        .iter()
        .rev()
        .take_while(|item| item.index.is_none())
        .last()
        .map_or(placed[at].area.y, |item| item.area.y);
    let top = match selected {
        0 => 0,
        _ => introduced_at,
    };
    let total = placed.iter().map(|item| item.area.bottom()).max();

    kept.min(top)
        .max(placed[at].area.bottom().saturating_sub(height))
        .min(total.unwrap_or(0).saturating_sub(height))
}

fn draw_typed(frame: &mut Frame, app: &App, value: Rect) -> Option<Position> {
    let input = &app.entry_page()?.typing.as_ref()?.input;
    let skipped = input.visual_scroll(usize::from(value.width.saturating_sub(1)));
    let text = Paragraph::new(input.value())
        .style(app.colors.selected.patch(app.colors.field))
        .scroll((0, columns(skipped)));
    frame.render_widget(Clear, value);
    frame.render_widget(text, value);
    let cursor = input.visual_cursor().saturating_sub(skipped);

    Some(Position::new(
        value.x + u16::try_from(cursor).ok()?,
        value.y,
    ))
}

fn draw_item(
    frame: &mut Frame,
    place: Rect,
    app: &mut App,
    content: Content,
    index: Option<usize>,
    is_selected: bool,
    skipped: u16,
) {
    let target = index.map(Target::Item);
    let hovered = app.pointer.is_some_and(|pointer| place.contains(pointer));
    let marked = match (is_selected, hovered) {
        (true, _) => Some(app.colors.selected),
        (_, true) => Some(app.colors.hover),
        _ => None,
    };
    let from = |x: u16, down: u16| {
        Rect {
            x: place.x + x,
            y: place.y + down,
            width: place.width.saturating_sub(x),
            height: place.height.saturating_sub(down),
        }
        .intersection(place)
    };
    match content {
        Content::Problem(text) => frame.render_widget(text.scroll((skipped, 0)), place),
        Content::Button(face) => {
            let before = Rect {
                x: place.x.saturating_sub(1),
                width: place.width + 1,
                ..place
            };
            button(frame, app, before, face, is_selected, target);
        }
        Content::Heading(heading) => {
            let line = match app.icons() {
                IconSet::Plain => "-",
                _ => "─",
            };
            let used = columns(Line::raw(heading.as_str()).width()) + EDGE * 2 + 1;
            let rule = line.repeat(usize::from(place.width.saturating_sub(used)));
            let spans = vec![
                Span::raw(format!("{heading} ")),
                Span::styled(rule, app.colors.dim),
            ];
            frame.render_widget(Line::from(spans), from(EDGE, 0));
        }
        Content::Field {
            label,
            value,
            box_x,
            box_width,
            picks,
        } => {
            let boxed = Rect {
                width: box_width,
                ..from(box_x, 0)
            }
            .intersection(place);
            if let Some(target) = target {
                app.hits.add(place, target.clone());
                app.hits.add(boxed, target);
            }
            if skipped == 0 {
                let label = Line::from(Span::styled(label, app.colors.dim));
                frame.render_widget(label, from(EDGE, 0));
            }
            field(
                frame,
                app,
                boxed,
                value.scroll((skipped, 0)),
                picks.then_some(Icon::Opened),
                marked,
            );
            if is_selected && skipped == 0 {
                let typed_into = Rect {
                    height: 1,
                    ..inside_a_field(boxed)
                };
                if let Some(cursor) = draw_typed(frame, app, typed_into.intersection(boxed)) {
                    frame.set_cursor_position(cursor);
                }
            }
        }
        Content::Listed { row, version_at } => {
            if let Some(target) = target {
                app.hits.add(place, target);
            }
            if let Some(style) = marked {
                frame.buffer_mut().set_style(place, style);
            }
            let shown_lines = row.lines.into_iter().skip(usize::from(skipped));
            for (down, line) in shown_lines.enumerate() {
                frame.render_widget(line, from(EDGE, columns(down)));
            }
            if let Some(down) = version_at.1.checked_sub(skipped) {
                frame.render_widget(row.version, from(version_at.0, down));
            }
            if let Some(beside) = &row.art {
                if let Some(down) = beside.line.checked_sub(skipped) {
                    if EDGE + beside.column + 2 <= place.width && down < place.height {
                        let (x, y) = (place.x + EDGE + beside.column, place.y + down);
                        draw_art(frame, x, y, app, &beside.art);
                    }
                }
            }
        }
        Content::Fact {
            label,
            value,
            value_x,
        } => {
            if let Some(target) = target {
                app.hits.add(place, target);
                if let Some(style) = marked {
                    frame.buffer_mut().set_style(place, style);
                }
            }
            if skipped == 0 {
                frame.render_widget(label, from(EDGE, 0));
            }
            frame.render_widget(value.scroll((skipped, 0)), from(value_x, 0));
        }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(entry) = app.entry_on_page() else {
        return;
    };
    let selected = app.entry_page().map(|page| page.selected);

    draw_entry(frame, area, app, &entry, selected, false);
}

pub fn draw_entry(
    frame: &mut Frame,
    area: Rect,
    app: &mut App,
    entry: &Entry,
    selected: Option<usize>,
    fills: bool,
) {
    let area = Rect {
        width: area.width.min(WIDEST),
        ..area
    };
    let rows = app.rows_of_page(entry);
    let placed = lay_out(app, entry, &rows, area.width, fills);
    let mut scroll = 0;
    if let Some(selected) = selected {
        let kept = app.entry_page().map_or(0, |page| page.scroll);
        scroll = scrolled_to_show(&placed, selected, area.height, kept);
        if let Some(page) = app.entry_page_mut() {
            page.scroll = scroll;
        }
    }

    for item in placed {
        let skipped = scroll.saturating_sub(item.area.y);
        if skipped >= item.area.height || item.area.y.saturating_sub(scroll) >= area.height {
            continue;
        }
        let place = Rect {
            x: area.x + item.area.x,
            y: area.y + item.area.y.saturating_sub(scroll),
            height: item.area.height - skipped,
            ..item.area
        }
        .intersection(area);
        let is_selected = selected.is_some() && item.index == selected;
        draw_item(
            frame,
            place,
            app,
            item.content,
            item.index,
            is_selected,
            skipped,
        );
    }
}
