use mcman_edit::Entry;
use ratatui::{layout::Rect, text::Line, widgets::Paragraph};

use super::content::{button_of, fact_of, field_of, FieldShown};
use crate::{
    app::{entries_by_id, App, PageRow},
    view::{
        controls::{BoxedValue, ButtonFace, BUTTON_PADDING, IN_A_BOX},
        tree::{self, ListedRow, BEFORE_A_VERSION},
        wrapped,
    },
};

pub(super) const EDGE: u16 = 1;
const AFTER_A_LABEL: u16 = 3;
const BETWEEN_BUTTONS: u16 = 1;

pub(super) enum PageElement {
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

pub(super) struct FieldBox {
    pub label: String,
    pub value: Paragraph<'static>,
    pub x: u16,
    pub width: u16,
    pub picks: bool,
}

pub(super) struct Fact {
    pub label: Line<'static>,
    pub value: Paragraph<'static>,
    pub value_x: u16,
}

pub(super) struct PlacedElement {
    pub area: Rect,
    pub content: PageElement,
    pub index: Option<usize>,
}

pub(super) fn columns(width: usize) -> u16 {
    u16::try_from(width).unwrap_or(u16::MAX)
}

fn lines_of(text: &Paragraph, width: u16) -> u16 {
    columns(text.line_count(width).max(1))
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

pub(super) fn lay_out(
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
