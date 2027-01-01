mod content;
mod layout;

use mcman_edit::Entry;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Clear,
    Frame,
};

use self::layout::{columns, lay_out, Fact, FieldBox, PageElement, PlacedElement, EDGE};
use crate::{
    app::{App, PageRow},
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{
        column::{self, Visible},
        controls::{BoxedValue, ButtonFace},
        text_field,
        tree::ListedRow,
        tree_layout::draw_art,
    },
};

const WIDEST: u16 = 100;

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
