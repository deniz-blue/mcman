use std::path::PathBuf;

use mcman_edit::addon_name;
use mcman_editing::additions::PlannedAddon;
use ratatui::{layout::Rect, style::Style, text::Line};

use crate::{
    app::{drawn::Drawn, mouse::Mouse, ValueMenu},
    art::IconArt,
    colors::Colors,
    icons::{Icon, IconSet},
    pictures::{Painter, Pictures},
    settings::{Setting, Settings},
};

pub(crate) struct Notice {
    pub text: String,
    pub is_problem: bool,
}

#[derive(Default)]
pub(crate) struct ToOpen {
    pub in_editor: Option<PathBuf>,
    pub url: Option<String>,
}

pub(crate) struct Ui {
    pub settings: Settings,
    pub colors: Colors,
    pub pictures: Pictures,
    pub art: IconArt,
    pub drawn: Drawn,
    pub mouse: Mouse,
    pub value_menu: Option<ValueMenu>,
    pub notice: Option<Notice>,
    pub asking_to_quit: bool,
    pub asking_before_editing: Option<&'static str>,
    pub to_open: ToOpen,
    pub quit: bool,
}

impl Ui {
    pub(crate) fn new(asking_before_editing: Option<&'static str>) -> Self {
        Self {
            settings: Settings::default(),
            colors: Colors::default(),
            pictures: Pictures::default(),
            art: IconArt::default(),
            drawn: Drawn::default(),
            mouse: Mouse::default(),
            value_menu: None,
            notice: None,
            asking_to_quit: false,
            asking_before_editing,
            to_open: ToOpen::default(),
            quit: false,
        }
    }

    pub(crate) fn quit(&mut self) {
        self.quit = true;
    }

    pub(crate) fn is_pointer_over(&self, area: Rect) -> bool {
        self.mouse.at.is_some_and(|pointer| area.contains(pointer))
    }

    pub(crate) fn highlight_of(&self, area: Rect, is_selected: bool) -> Option<Style> {
        match (is_selected, self.is_pointer_over(area)) {
            (true, _) => Some(self.colors.selected),
            (false, true) => Some(self.colors.hover),
            (false, false) => None,
        }
    }

    pub(crate) fn is_asking_a_question(&self) -> bool {
        self.asking_before_editing.is_some() || self.asking_to_quit
    }

    pub(crate) fn icons(&self) -> IconSet {
        let images_by_default = self.settings.images && self.pictures.row_icon_painter().is_some();

        self.settings.icons.unwrap_or(if images_by_default {
            IconSet::Original
        } else {
            IconSet::Emoji
        })
    }

    pub(crate) fn busy_line(&self) -> Line<'static> {
        Line::styled(self.icons().icon(Icon::Busy), self.colors.dim)
    }

    pub(crate) fn icon_painter(&self) -> Option<Painter> {
        self.pictures
            .row_icon_painter()
            .filter(|_| self.icons().is_drawn_as_images())
    }

    pub(crate) fn glyphed(&self, glyph: &str, text: &str) -> String {
        if self.icons().has_pictures() {
            format!("{glyph} {text}")
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn offered_choices(&self, setting: Setting) -> Vec<&'static str> {
        let mut choices = setting.choices();

        if setting == Setting::Icons && self.pictures.row_icon_painter().is_none() {
            choices.truncate(IconSet::Original as usize);
        }

        choices
    }

    pub(crate) fn apply_picture_setting(&mut self) {
        self.pictures.show(self.settings.images);
    }

    pub(crate) fn fit_to(&mut self, columns: u16) {
        if self.drawn.columns != columns {
            self.drawn.columns = columns;
            self.pictures.forget_which_were_shown_empty();
        }
    }

    pub(crate) fn say(&mut self, icon: Icon, text: &str) {
        self.notice = Some(Notice {
            text: self.icons().before(icon, text),
            is_problem: false,
        });
    }

    pub(crate) fn complain(&mut self, text: impl std::fmt::Display) {
        self.notice = Some(Notice {
            text: self.icons().before(Icon::Error, &text.to_string()),
            is_problem: true,
        });
    }

    pub(crate) fn report(
        &mut self,
        added: &[PlannedAddon],
        unavailable: &[String],
        mut problems: Vec<String>,
    ) {
        let names: Vec<String> = added
            .iter()
            .map(|planned| addon_name(&planned.addition.addon))
            .collect();
        if !unavailable.is_empty() {
            problems.insert(0, format!("no version of {}", unavailable.join(", ")));
        }
        let mut parts = Vec::new();
        if !names.is_empty() {
            parts.push(self.icons().before(Icon::Add, &names.join(", ")));
        }
        let is_problem = !problems.is_empty();
        if is_problem {
            parts.push(self.icons().before(Icon::Error, &problems.join(", ")));
        }
        self.notice = Some(Notice {
            text: parts.join("  "),
            is_problem,
        });
    }

    pub(crate) fn most_entries_in_a_notice(&self) -> usize {
        (self.drawn.page_rows / 2).saturating_sub(3).max(3)
    }

    pub(crate) fn edit_file(&mut self, path: PathBuf) {
        self.to_open.in_editor = Some(path).filter(|path| path.is_file());
    }

    pub(crate) fn open_folder(&mut self, folder: Option<PathBuf>) {
        if let Some(folder) = folder {
            self.to_open.url = Some(folder.display().to_string());
        }
    }

    pub(crate) fn open_link(&mut self, url: String) {
        let is_web = ["https://", "http://"]
            .iter()
            .any(|start| url.starts_with(start));
        if is_web {
            self.to_open.url = Some(url);
        } else {
            self.complain(format!("only web links open from here, not {url}"));
        }
    }
}
