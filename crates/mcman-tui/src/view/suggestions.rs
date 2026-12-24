use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{App, Folder},
    icons::Icon,
    view::{popup, tinted},
};

const EDGE: usize = 1;
const GAP: usize = 3;
const SEPARATOR: &str = "/";
const MOST_SHOWN: usize = 10;

struct Columns {
    icon: usize,
    path: usize,
    words: usize,
}

impl Columns {
    fn of(app: &App, folders: &[Folder]) -> Self {
        let widest = |of: fn(&Folder) -> usize| folders.iter().map(of).max().unwrap_or(0);
        let icon = match app.icons().has_pictures() {
            true => app.icons().icon(Icon::FolderClosed).width() + 1,
            false => 0,
        };

        Self {
            icon,
            path: widest(|folder| folder.path.width()) + SEPARATOR.len(),
            words: widest(|folder| folder.words.width()),
        }
    }

    fn across(&self) -> usize {
        EDGE + self.icon + self.path + GAP + self.words + EDGE
    }

    fn row(&self, app: &App, folder: &Folder, typed: &str, width: usize) -> Line<'static> {
        let mut spans = vec![Span::raw(" ".repeat(EDGE))];
        if self.icon > 0 {
            let icon = app.icons().icon(Icon::FolderClosed);
            spans.push(Span::styled(icon, tinted(app, Icon::FolderClosed)));
            spans.push(Span::raw(" "));
        }
        let lower = folder.path.to_ascii_lowercase();
        let found = lower.find(&typed.to_ascii_lowercase()).unwrap_or_default();
        let (before, rest) = folder.path.split_at(found);
        let (matched, after) = rest.split_at(typed.len().min(rest.len()));
        spans.push(Span::raw(before.to_owned()));
        spans.push(Span::styled(matched.to_owned(), Modifier::BOLD));
        spans.push(Span::raw(format!("{after}{SEPARATOR}")));

        if width >= self.across() && !folder.words.is_empty() {
            let pad = self.path - folder.path.width() - SEPARATOR.len() + GAP;
            spans.push(Span::raw(" ".repeat(pad)));
            spans.push(Span::styled(folder.words, app.colors.dim));
        }

        Line::from(spans)
    }
}

pub fn place(app: &App, area: Rect, named_row: Rect, indent: u16) -> Rect {
    let Some(naming) = app.naming() else {
        return Rect::default();
    };
    let columns = Columns::of(app, &naming.folders);
    let width = u16::try_from(columns.across()).unwrap_or(u16::MAX) + popup::BORDERS;
    let shown = naming.suggestions().len().min(MOST_SHOWN);
    let at_most = naming.folders.len().min(MOST_SHOWN);

    popup::place(area, named_row, indent, width, shown, at_most)
}

pub fn draw(frame: &mut Frame, place: Rect, app: &mut App) {
    let Some(naming) = app.naming() else {
        return;
    };
    let columns = Columns::of(app, &naming.folders);
    let width = usize::from(place.width.saturating_sub(popup::BORDERS));
    let typed = naming.input.value().trim();
    let selected = naming.highlighted();
    let lines = naming
        .suggestions()
        .into_iter()
        .map(|folder| columns.row(app, folder, typed, width))
        .collect();

    popup::draw(frame, place, app, lines, selected);
}
