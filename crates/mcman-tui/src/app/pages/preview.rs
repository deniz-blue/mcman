use std::path::PathBuf;

use mcman_edit::EntryId;
use mcman_editing::disk::FilePreview;
use ratatui::{layout::Rect, text::Line, Frame};

use super::{
    help::HelpPage,
    keys::{KeyTable, PageKey, ENTER},
    requests::PageRequest,
    Page,
};
use crate::{
    app::{commands::Shortcut, pack::KnownPack, ui::Ui},
    hits::ClickTarget,
    icons::Icon,
    view::{
        bold,
        text::{field_line, ScrolledText, TextScroll},
    },
};

const QUESTION_MARK: &[Shortcut] = &[Shortcut::letter("?", '?')];

pub struct PreviewPage {
    pub id: EntryId,
    pub path: PathBuf,
    pub content: Option<Result<FilePreview, String>>,
    pub scroll: TextScroll,
}

impl PreviewPage {
    const OPEN_IN_EDITOR: PageKey<Self> = PageKey {
        shortcuts: ENTER,
        words: |_, _, _| None,
        run: Some(|page, _, ui| {
            ui.edit_file(page.path.clone());
            PageRequest::Nothing
        }),
    };

    pub(crate) const KEYS: KeyTable<Self> = KeyTable(&[
        Self::OPEN_IN_EDITOR,
        PageKey {
            shortcuts: QUESTION_MARK,
            words: |_, _, _| Some("keys"),
            run: Some(|_, _, _| PageRequest::Open(Page::Help(HelpPage::default()))),
        },
        PageKey::BACK,
    ]);

    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, pack: &KnownPack, ui: &mut Ui) {
        let lines = self.lines(pack, ui);
        let area = if matches!(self.content, Some(Ok(FilePreview::Text { .. }))) {
            Self::draw_open_in_editor(frame, area, ui)
        } else {
            area
        };
        frame.render_stateful_widget(ScrolledText(lines), area, &mut self.scroll);
    }

    fn draw_open_in_editor(frame: &mut Frame, area: Rect, ui: &mut Ui) -> Rect {
        let row = Rect {
            height: 1.min(area.height),
            ..area
        };
        let words = Line::styled(" open in editor ", ui.colors.selected);
        let button = Rect {
            width: u16::try_from(words.width())
                .unwrap_or(row.width)
                .min(row.width),
            ..row
        };
        if let Some(shortcut) = Self::OPEN_IN_EDITOR.shortcuts.first() {
            ui.hits.add(button, ClickTarget::Key(shortcut.press()));
        }
        frame.render_widget(words, button);

        Rect {
            y: area.y + 2.min(area.height),
            height: area.height.saturating_sub(2),
            ..area
        }
    }

    fn lines(&self, pack: &KnownPack, ui: &Ui) -> Vec<Line<'static>> {
        let shown = self.path.strip_prefix(pack.root()).unwrap_or(&self.path);
        let mut lines = vec![
            Line::styled(shown.display().to_string(), bold()),
            Line::default(),
        ];

        match &self.content {
            None => lines.push(Line::styled(ui.icons().icon(Icon::Busy), ui.colors.dim)),
            Some(Err(error)) => lines.push(Line::styled(
                ui.icons().before(Icon::Error, error),
                ui.colors.bad,
            )),
            Some(Ok(FilePreview::Jar(fields))) => {
                lines.extend(
                    fields
                        .iter()
                        .map(|(label, value)| field_line(ui, label, value)),
                );
            }
            Some(Ok(FilePreview::Binary { size })) => {
                lines.push(Line::styled(
                    format!("not text, {size} bytes"),
                    ui.colors.dim,
                ));
            }
            Some(Ok(FilePreview::Text { text, is_cut })) => {
                lines.extend(
                    text.lines()
                        .map(|line| Line::raw(line.replace('\t', "    "))),
                );
                if *is_cut {
                    lines.push(Line::styled("only the first 64 kB", ui.colors.dim));
                }
            }
        }

        lines
    }
}
