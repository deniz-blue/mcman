use mcman_edit::EntryId;
use mcman_jar::DeclaredMod;
use ratatui::{layout::Rect, text::Line, Frame};

use super::{
    behaviour::{AfterReload, DrawFromTheApp, HasKeyTable, PageBehaviour},
    help::HelpPage,
    keys::{KeyTable, PageKey, ENTER},
    requests::PageRequest,
    Page,
};
use crate::{
    app::{
        commands::Shortcut,
        crumbs::{crumb, Crumb, Go},
        jobs::Awaited,
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    file_preview::{FilePreview, PreviewedFile},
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
    pub file: PreviewedFile,
    pub content: Option<Result<FilePreview, String>>,
    pub(crate) awaited: Awaited<Result<FilePreview, String>>,
    pub scroll: TextScroll,
}

impl HasKeyTable for PreviewPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        Self::OPEN_IN_EDITOR,
        PageKey {
            shortcuts: QUESTION_MARK,
            words: |_, _, _| Some("keys"),
            run: Some(|_, _, _| PageRequest::Open(Page::Help(Box::new(HelpPage::default())))),
        },
        PageKey::BACK,
    ]);
}

impl PreviewPage {
    const OPEN_IN_EDITOR: PageKey<Self> = PageKey {
        shortcuts: ENTER,
        words: |_, _, _| None,
        run: Some(|page, _, ui| {
            if let PreviewedFile::OnDisk(path) = &page.file {
                ui.edit_file(path.clone());
            }
            PageRequest::Nothing
        }),
    };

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
            ui.drawn
                .hits
                .add(button, ClickTarget::Key(shortcut.press()));
        }
        frame.render_widget(words, button);

        Rect {
            y: area.y + 2.min(area.height),
            height: area.height.saturating_sub(2),
            ..area
        }
    }

    fn jar_lines(declared: &DeclaredMod, ui: &Ui) -> Vec<Line<'static>> {
        let loader = declared.loader.platform().title();

        [
            ("name", declared.name.as_deref()),
            ("version", declared.version.as_deref()),
            ("for", Some(loader)),
        ]
        .into_iter()
        .filter_map(|(label, value)| {
            let value = value.filter(|value| !value.is_empty())?;

            Some(field_line(ui, label, value))
        })
        .collect()
    }

    fn lines(&self, pack: &KnownPack, ui: &Ui) -> Vec<Line<'static>> {
        let path = self.file.path();
        let shown = path.strip_prefix(pack.root()).unwrap_or(&path);
        let mut lines = vec![
            Line::styled(shown.display().to_string(), bold()),
            Line::default(),
        ];

        match &self.content {
            None => lines.push(ui.busy_line()),
            Some(Err(error)) => lines.push(Line::styled(
                ui.icons().before(Icon::Error, error),
                ui.colors.bad,
            )),
            Some(Ok(FilePreview::Jar(declared))) => lines.extend(Self::jar_lines(declared, ui)),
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

impl PageBehaviour for PreviewPage {
    fn receive(&mut self) -> PageRequest {
        if let Some(content) = self.awaited.take_if_arrived() {
            self.content = Some(content);
        }

        PageRequest::Nothing
    }

    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll.row))
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let lines = self.lines(pack, ui);
        let can_be_edited = matches!(
            (&self.content, &self.file),
            (Some(Ok(FilePreview::Text { .. })), PreviewedFile::OnDisk(_))
        );
        let area = if can_be_edited {
            Self::draw_open_in_editor(frame, area, ui)
        } else {
            area
        };
        frame.render_stateful_widget(ScrolledText(lines), area, &mut self.scroll);

        None
    }

    fn add_crumbs(&self, app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        let here = Go::Depth(depth);
        match app.entry_page_under(depth) {
            Some(_) => crumbs.push(crumb(None, "file", here)),
            None => app.add_crumbs_down_to(&self.id, here, crumbs),
        }
    }

    fn entry_it_is_about(&self) -> Option<&EntryId> {
        Some(&self.id)
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Follows(&mut self.id)
    }
}
