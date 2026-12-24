use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Page, PickOption},
    hits::Target,
    icons::Icon,
    view::{after_icons, popup, tinted, tree_layout::indent_under_the_name},
};

const EDGE: usize = 1;
const GAP: usize = 3;

struct Columns {
    mark: usize,
    label: usize,
    note: usize,
}

fn logos_of(app: &App, option: &PickOption) -> Vec<Icon> {
    if !app.icons().has_pictures() {
        return Vec::new();
    }

    match Icon::of_platform_named(&option.label) {
        Some(platform) => vec![Icon::Platform, platform],
        None => option.logo.into_iter().collect(),
    }
}

fn logos_and_label(app: &App, option: &PickOption) -> Line<'static> {
    Line::from(after_icons(app, logos_of(app, option), &option.label))
}

impl Columns {
    fn of(app: &App, options: &[PickOption], has_a_mark: bool) -> Self {
        let icons = app.icons();
        let widest = |of: &dyn Fn(&PickOption) -> usize| options.iter().map(of).max().unwrap_or(0);
        Self {
            mark: match has_a_mark {
                true => icons.icon(Icon::Chosen).width() + 1,
                false => 0,
            },
            label: widest(&|option| logos_and_label(app, option).width()),
            note: widest(&|option| option.note.width()),
        }
    }

    fn without_notes(&self) -> usize {
        EDGE + self.mark + self.label + EDGE
    }

    fn with_notes(&self) -> usize {
        match self.note {
            0 => self.without_notes(),
            note => self.without_notes() + GAP + note,
        }
    }

    fn row(&self, app: &App, option: &PickOption, is_current: bool, width: usize) -> Line<'static> {
        let icons = app.icons();
        let mut spans = vec![Span::raw(" ".repeat(EDGE))];
        if self.mark > 0 {
            let mark = match is_current {
                true => icons.icon(Icon::Chosen),
                false => "",
            };
            spans.push(Span::styled(mark, tinted(app, Icon::Chosen)));
            spans.push(Span::raw(" ".repeat(self.mark - mark.width())));
        }
        let label = logos_and_label(app, option);
        let gap = self.label.saturating_sub(label.width());
        spans.extend(label.spans);
        spans.push(Span::raw(" ".repeat(gap)));
        if width >= self.with_notes() && self.note > 0 {
            spans.push(Span::raw(" ".repeat(GAP)));
            spans.push(Span::styled(option.note.clone(), app.colors.dim));
        }

        Line::from(spans)
    }
}

fn anchor(app: &App, area: Rect) -> (Rect, u16) {
    let target = match app.page() {
        Page::Tree => Some(Target::Row(app.cursor)),
        Page::Entry(page) => Some(Target::Item(page.selected)),
        Page::Confirm(confirm) => Some(Target::Item(confirm.selected)),
        _ => None,
    };
    let row = target.and_then(|target| app.hits.area_of(&target));
    let Some(row) = row else {
        return (Rect { height: 0, ..area }, 0);
    };
    let indent = match app.page() {
        Page::Tree => indent_under_the_name(app),
        _ => row.x.saturating_sub(area.x),
    };

    (row, indent)
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(menu) = &app.value_menu else {
        return;
    };
    let columns = Columns::of(app, &menu.options, menu.current.is_some());
    let across = |columns: usize| u16::try_from(columns).unwrap_or(u16::MAX) + popup::BORDERS;
    let width = match across(columns.with_notes()) <= area.width {
        true => across(columns.with_notes()),
        false => across(columns.without_notes()),
    };
    let (row, indent) = anchor(app, area);
    let count = menu.options.len();
    let place = popup::place(area, row, indent, width, count, count);
    let inside = usize::from(place.width.saturating_sub(popup::BORDERS));
    let selected = menu.selected;
    let lines = menu
        .options
        .iter()
        .enumerate()
        .map(|(index, option)| columns.row(app, option, menu.current == Some(index), inside))
        .collect();

    popup::draw(frame, place, app, lines, Some(selected));
}
