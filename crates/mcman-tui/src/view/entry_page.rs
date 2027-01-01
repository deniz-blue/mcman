use mcman_edit::{Entry, EntryField, FieldKind};
use mcman_model::addons::AddonMeta;
use mcman_types::Side;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Clear, Paragraph},
    Frame,
};

use crate::{
    app::{
        commands::{UserCommand, BUILD, DELETE, MOVE, PLAY, SAVE_AS, UPDATE},
        contents_summary, entries_by_id, version_is_picked_from_a_list, yes_or_no, App, PageRow,
        OVERWRITE_PROPERTY,
    },
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{
        after_icon,
        column::{self, Visible},
        controls::{underlining, BoxedValue, ButtonFace, BUTTON_PADDING, IN_A_BOX},
        minecraft_mark, text_field,
        tree::{
            self, addon_icon, contents_of, known_version, source_value, ListedRow, BEFORE_A_VERSION,
        },
        tree_layout::draw_art,
        wrapped,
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

enum PageElement {
    Problem(Paragraph<'static>),
    Field(FieldBox),
    Button(ButtonFace),
    Heading(String),
    Listed {
        row: ListedRow,
        version_at: (u16, u16),
    },
    Fact(Fact),
}

struct FieldBox {
    label: String,
    value: Paragraph<'static>,
    x: u16,
    width: u16,
    picks: bool,
}

struct Fact {
    label: Line<'static>,
    value: Paragraph<'static>,
    value_x: u16,
}

struct PlacedElement {
    area: Rect,
    content: PageElement,
    index: Option<usize>,
}

fn columns(width: usize) -> u16 {
    u16::try_from(width).unwrap_or(u16::MAX)
}

fn lines_of(text: &Paragraph, width: u16) -> u16 {
    columns(text.line_count(width).max(1))
}

fn side_of(app: &App, entry: &Entry) -> &'static str {
    let side = Entry::effective_side(&app.pack.entries, &entry.id);

    side.unwrap_or(Side::Both).name()
}

fn overwrite_of(app: &App, entry: &Entry) -> &'static str {
    let overwrites = Entry::effective_overwrite(&app.pack.entries, &entry.id);

    yes_or_no(overwrites.unwrap_or(true))
}

fn written_or_dim(app: &App, text: &str, is_written: bool) -> Line<'static> {
    if is_written {
        Line::raw(text.to_owned())
    } else {
        Line::styled(text.to_owned(), app.ui.colors.dim)
    }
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
        AddonMeta::SIDE_PROPERTY => written_or_dim(app, side_of(app, entry), is_written),
        OVERWRITE_PROPERTY => written_or_dim(app, overwrite_of(app, entry), is_written),
        _ => match (&field.value, &field.default) {
            (Some(value), _) => written_or_dim(app, value, true),
            (None, Some(default)) => written_or_dim(app, default, false),
            (None, None) => written_or_dim(app, "not set", false),
        },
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
            version_is_picked_from_a_list(entry),
        ),
        PageRow::Side => {
            let is_written = entry.meta.side.is_some();

            shown(
                "side",
                written_or_dim(app, side_of(app, entry), is_written),
                true,
            )
        }
        PageRow::Overwrite => {
            let is_written = entry.meta.overwrite.is_some();
            let value = written_or_dim(app, overwrite_of(app, entry), is_written);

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

fn fact_of(app: &App, entry: &Entry, row: &PageRow) -> Option<(Line<'static>, Line<'static>)> {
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
        let box_width = if fills {
            room
        } else {
            BoxedValue::width_for(widest_value, room)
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

struct PageBlock {
    x: u16,
    width: u16,
    height: u16,
    content: PageElement,
}

struct Blocks<'a> {
    app: &'a App,
    entry: &'a Entry,
    widths: Widths,
    width: u16,
    listed: std::vec::IntoIter<ListedRow>,
}

impl Blocks<'_> {
    fn block_of(&mut self, row: &PageRow) -> Option<PageBlock> {
        if let Some(field) = field_of(self.app, self.entry, row) {
            return Some(self.field(field));
        }
        if let Some(face) = button_of(self.app, self.entry, row) {
            return Some(self.button(face));
        }
        if let Some((label, value)) = fact_of(self.app, self.entry, row) {
            return Some(self.fact(label, value));
        }

        match row {
            PageRow::Problem(problem) => Some(self.problem(problem)),
            PageRow::Heading(heading) => {
                Some(self.across(1, PageElement::Heading(heading.clone())))
            }
            PageRow::Listed(_) => self.listed.next().map(|row| self.listed(row)),
            _ => None,
        }
    }

    fn across(&self, height: u16, content: PageElement) -> PageBlock {
        PageBlock {
            x: 0,
            width: self.width,
            height,
            content,
        }
    }

    fn field(&self, field: FieldShown) -> PageBlock {
        let value = wrapped(field.value);
        let height = lines_of(&value, self.widths.box_width - IN_A_BOX);
        let content = PageElement::Field(FieldBox {
            label: field.label,
            value,
            x: self.widths.box_x,
            width: self.widths.box_width,
            picks: field.picks,
        });

        self.across(height, content)
    }

    fn button(&self, face: ButtonFace) -> PageBlock {
        let natural = columns(face.words.width()) + BUTTON_PADDING * 2;
        let width = natural.min(self.width.saturating_sub(EDGE));
        let inside = width.saturating_sub(BUTTON_PADDING * 2);
        let height = lines_of(&wrapped(face.words.clone()), inside);

        PageBlock {
            x: EDGE,
            width,
            height,
            content: PageElement::Button(face),
        }
    }

    fn fact(&self, label: Line<'static>, value: Line<'static>) -> PageBlock {
        let value_x = match label.width() {
            0 => EDGE,
            _ => self.widths.fact_values_x,
        };
        let value = wrapped(value);
        let height = lines_of(&value, self.width.saturating_sub(value_x));
        let content = PageElement::Fact(Fact {
            label,
            value,
            value_x,
        });

        self.across(height, content)
    }

    fn problem(&self, problem: &str) -> PageBlock {
        let text = wrapped(Line::styled(problem.to_owned(), self.app.ui.colors.bad));
        let width = self.width.saturating_sub(EDGE * 2);

        PageBlock {
            x: EDGE,
            width,
            height: lines_of(&text, width),
            content: PageElement::Problem(text),
        }
    }

    fn listed(&self, row: ListedRow) -> PageBlock {
        let version_width = columns(row.version.width());
        let lines = columns(row.lines.len()).max(1);
        let end = row.lines.first().map_or(0, Line::width);
        let after_the_name = EDGE + columns(end) + BEFORE_A_VERSION;
        let at_the_edge = self.width.saturating_sub(EDGE + version_width);
        let version_at = if version_width == 0 || after_the_name <= at_the_edge {
            (at_the_edge, 0)
        } else {
            (EDGE + row.indent, lines)
        };
        let height = lines.max(version_at.1 + 1);

        self.across(height, PageElement::Listed { row, version_at })
    }
}

struct Flow<'a> {
    width: u16,
    y: u16,
    button_x: u16,
    buttons_height: u16,
    previous: Option<&'a PageRow>,
    follows_a_button: bool,
}

impl<'a> Flow<'a> {
    fn new(width: u16) -> Self {
        Self {
            width,
            y: 0,
            button_x: EDGE,
            buttons_height: 0,
            previous: None,
            follows_a_button: false,
        }
    }

    fn go_on_to(&mut self, row: &'a PageRow) {
        let is_button = row.is_a_button();
        self.follows_a_button = self.previous.is_some_and(PageRow::is_a_button);
        if self.follows_a_button && !is_button {
            self.y += self.buttons_height;
        }
        let starts_a_block = match row {
            PageRow::Heading(_) => true,
            PageRow::Problem(_) => false,
            _ if is_button => !self.follows_a_button,
            _ => matches!(self.previous, Some(PageRow::Problem(_))),
        };
        if starts_a_block && self.y > 0 {
            self.y += 1;
        }
        self.previous = Some(row);
    }

    fn area_of(&mut self, block: &PageBlock) -> Rect {
        if self.previous.is_some_and(PageRow::is_a_button) {
            return self.area_of_a_button(block.width, block.height);
        }
        let area = Rect::new(block.x, self.y, block.width, block.height);
        self.y += area.height;

        area
    }

    fn area_of_a_button(&mut self, width: u16, height: u16) -> Rect {
        let is_past_the_edge = self.button_x + width > self.width;
        if self.follows_a_button && is_past_the_edge {
            self.y += self.buttons_height + 1;
        }
        if !self.follows_a_button || is_past_the_edge {
            self.button_x = EDGE;
            self.buttons_height = 0;
        }
        self.buttons_height = self.buttons_height.max(height);
        let area = Rect::new(self.button_x, self.y, width, height);
        self.button_x += width + BETWEEN_BUTTONS;

        area
    }
}

fn lay_out(
    app: &App,
    entry: &Entry,
    rows: &[PageRow],
    width: u16,
    fills: bool,
) -> Vec<PlacedElement> {
    let by_id = entries_by_id(&app.pack.entries);
    let reached: Vec<&Entry> = rows
        .iter()
        .filter_map(|row| match row {
            PageRow::Listed(id) => by_id.get(id).copied(),
            _ => None,
        })
        .collect();
    let mut blocks = Blocks {
        app,
        entry,
        widths: Widths::of(app, entry, rows, width, fills),
        width,
        listed: tree::listed(app, &reached, width.saturating_sub(EDGE * 2)).into_iter(),
    };
    let mut flow = Flow::new(width);
    let mut placed = Vec::with_capacity(rows.len());
    let mut selectable = 0;

    for row in rows {
        flow.go_on_to(row);
        let Some(block) = blocks.block_of(row) else {
            continue;
        };
        let area = flow.area_of(&block);
        let index = row.is_selectable(entry).then_some(selectable);
        selectable += usize::from(index.is_some());
        placed.push(PlacedElement {
            area,
            content: block.content,
            index,
        });
    }

    placed
}

fn scrolled_to_show(placed: &[PlacedElement], selected: usize, height: u16, kept: u16) -> u16 {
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

fn draw_typed(frame: &mut Frame, app: &App, value: Rect) {
    let Some(typing) = app.entry_page().and_then(|page| page.typing.as_ref()) else {
        return;
    };
    frame.render_widget(Clear, value);
    let style = app.ui.colors.selected.patch(app.ui.colors.field);
    frame.buffer_mut().set_style(value, style);
    let cursor = text_field(frame, value, &typing.input, Span::default(), Style::new());
    frame.set_cursor_position(cursor);
}

struct ItemShown {
    place: Rect,
    skipped: u16,
    target: Option<ClickTarget>,
    marked: Option<Style>,
    is_selected: bool,
}

impl ItemShown {
    fn inset(&self, x: u16, down: u16) -> Rect {
        Rect {
            x: self.place.x + x,
            y: self.place.y + down,
            width: self.place.width.saturating_sub(x),
            height: self.place.height.saturating_sub(down),
        }
        .intersection(self.place)
    }

    fn draw_button(self, frame: &mut Frame, app: &mut App, face: ButtonFace) {
        let before = Rect {
            x: self.place.x.saturating_sub(1),
            width: self.place.width + 1,
            ..self.place
        };
        let face = ButtonFace {
            is_selected: self.is_selected,
            ..face
        };
        face.draw(&mut app.ui, frame, before, self.target);
    }

    fn draw_heading(self, frame: &mut Frame, app: &App, heading: &str) {
        let line = match app.ui.icons() {
            IconSet::Plain => "-",
            _ => "─",
        };
        let used = columns(Line::raw(heading).width()) + EDGE * 2 + 1;
        let rule = line.repeat(usize::from(self.place.width.saturating_sub(used)));
        let spans = vec![
            Span::raw(format!("{heading} ")),
            Span::styled(rule, app.ui.colors.dim),
        ];
        frame.render_widget(Line::from(spans), self.inset(EDGE, 0));
    }

    fn draw_field(self, frame: &mut Frame, app: &mut App, shown: FieldBox) {
        let boxed = Rect {
            width: shown.width,
            ..self.inset(shown.x, 0)
        }
        .intersection(self.place);
        if let Some(target) = &self.target {
            app.ui.drawn.hits.add(self.place, target.clone());
            app.ui.drawn.hits.add(boxed, target.clone());
        }
        if self.skipped == 0 {
            let label = Line::from(Span::styled(shown.label, app.ui.colors.dim));
            frame.render_widget(label, self.inset(EDGE, 0));
        }
        if let Some(style) = self.marked {
            frame.buffer_mut().set_style(boxed, style);
        }
        let value = shown.value.scroll((self.skipped, 0));
        let value = BoxedValue {
            value,
            mark: shown.picks.then(|| app.ui.icons().icon(Icon::Opened)),
            colors: app.ui.colors,
        };
        frame.render_widget(value, boxed);
        if self.is_selected && self.skipped == 0 {
            let typed_into = Rect {
                height: 1,
                ..BoxedValue::inside(boxed)
            };
            draw_typed(frame, app, typed_into.intersection(boxed));
        }
    }

    fn draw_listed(self, frame: &mut Frame, app: &mut App, row: ListedRow, version_at: (u16, u16)) {
        let place = self.place;
        if let Some(target) = &self.target {
            app.ui.drawn.hits.add(place, target.clone());
        }
        if let Some(style) = self.marked {
            frame.buffer_mut().set_style(place, style);
        }
        let shown_lines = row.lines.into_iter().skip(usize::from(self.skipped));
        for (down, line) in shown_lines.enumerate() {
            frame.render_widget(line, self.inset(EDGE, columns(down)));
        }
        if let Some(down) = version_at.1.checked_sub(self.skipped) {
            frame.render_widget(row.version, self.inset(version_at.0, down));
        }
        if let Some(beside) = &row.art {
            if let Some(down) = beside.line.checked_sub(self.skipped) {
                if EDGE + beside.column + 2 <= place.width && down < place.height {
                    let (x, y) = (place.x + EDGE + beside.column, place.y + down);
                    draw_art(frame, x, y, app, &beside.art);
                }
            }
        }
    }

    fn draw_fact(self, frame: &mut Frame, app: &mut App, fact: Fact) {
        if let Some(target) = &self.target {
            app.ui.drawn.hits.add(self.place, target.clone());
            if let Some(style) = self.marked {
                frame.buffer_mut().set_style(self.place, style);
            }
        }
        if self.skipped == 0 {
            frame.render_widget(fact.label, self.inset(EDGE, 0));
        }
        let value = fact.value.scroll((self.skipped, 0));
        frame.render_widget(value, self.inset(fact.value_x, 0));
    }
}

fn draw_item(
    frame: &mut Frame,
    app: &mut App,
    visible: Visible,
    item: PlacedElement,
    is_selected: bool,
) {
    let Visible { place, skipped } = visible;
    let hovered = app
        .ui
        .mouse
        .at
        .is_some_and(|pointer| place.contains(pointer));
    let marked = match (is_selected, hovered) {
        (true, _) => Some(app.ui.colors.selected),
        (_, true) => Some(app.ui.colors.hover),
        _ => None,
    };
    let shown = ItemShown {
        place,
        skipped,
        target: item.index.map(ClickTarget::Item),
        marked,
        is_selected,
    };

    match item.content {
        PageElement::Problem(text) => frame.render_widget(text.scroll((skipped, 0)), place),
        PageElement::Button(face) => shown.draw_button(frame, app, face),
        PageElement::Heading(heading) => shown.draw_heading(frame, app, &heading),
        PageElement::Field(field) => shown.draw_field(frame, app, field),
        PageElement::Listed { row, version_at } => shown.draw_listed(frame, app, row, version_at),
        PageElement::Fact(fact) => shown.draw_fact(frame, app, fact),
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(entry) = app.entry_on_page() else {
        return;
    };

    draw_entry(frame, area, app, &entry, false);
}

pub fn draw_entry(frame: &mut Frame, area: Rect, app: &mut App, entry: &Entry, fills: bool) {
    let selected = app.entry_page().map(|page| page.selected);
    let area = Rect {
        width: area.width.min(WIDEST),
        ..area
    };
    let rows = PageRow::all_of(&app.pack, entry);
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
        let Some(visible) = column::visible_part(area, item.area, scroll) else {
            continue;
        };
        let is_selected = selected.is_some() && item.index == selected;
        draw_item(frame, app, visible, item, is_selected);
    }
}
