use std::{path::PathBuf, time::Instant};

use mcman_edit::InsertionPoint;
use mcman_model::addons::AddonSource;
use ratatui::layout::{Position, Rect};

use crate::{
    app::{AfterSaving, LauncherSearch, ValueMenu},
    art::IconArt,
    colors::Colors,
    hits::{ClickTarget, Hits},
    icons::{Icon, IconSet},
    pictures::{Painter, Pictures},
    settings::{Setting, Settings},
    worker::WorkerRequest,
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

pub(crate) struct QuickAdd {
    pub generation: u64,
    pub place: InsertionPoint,
    pub addon: AddonSource,
}

pub(crate) struct Ui {
    pub settings: Settings,
    pub settings_file: Option<PathBuf>,
    pub colors: Colors,
    pub hits: Hits,
    pub pointer: Option<Position>,
    pub last_click: Option<(Instant, ClickTarget)>,
    pub pictures: Pictures,
    pub art: IconArt,
    pub painter: Option<Painter>,
    pub page_rows: usize,
    pub page_can_scroll: bool,
    pub frame_columns: u16,
    pub sides_of_the_search: Option<(Rect, Rect)>,
    pub panel_from: Option<u16>,
    pub value_menu: Option<ValueMenu>,
    pub notice: Option<Notice>,
    pub busy: Option<&'static str>,
    pub worker_requests: Vec<WorkerRequest>,
    pub generations: u64,
    pub asking_to_quit: bool,
    pub asking_before_editing: Option<&'static str>,
    pub quick_add: Option<QuickAdd>,
    pub after_saving: Option<AfterSaving>,
    pub to_open: ToOpen,
    pub launcher_search: LauncherSearch,
    pub quit: bool,
}

impl Ui {
    pub(crate) fn new(asking_before_editing: Option<&'static str>) -> Self {
        Self {
            settings: Settings::default(),
            settings_file: None,
            colors: Colors::default(),
            hits: Hits::default(),
            pointer: None,
            last_click: None,
            pictures: Pictures::default(),
            art: IconArt::default(),
            painter: None,
            page_rows: 10,
            page_can_scroll: false,
            frame_columns: 80,
            sides_of_the_search: None,
            panel_from: None,
            value_menu: None,
            notice: None,
            busy: None,
            worker_requests: Vec::new(),
            generations: 0,
            asking_to_quit: false,
            asking_before_editing,
            quick_add: None,
            after_saving: None,
            to_open: ToOpen::default(),
            launcher_search: LauncherSearch::default(),
            quit: false,
        }
    }

    pub(crate) fn row_icon_painter(&self) -> Option<Painter> {
        self.painter.clone().filter(Painter::draws_row_icons)
    }

    pub(crate) fn icon_painter(&self) -> Option<Painter> {
        self.row_icon_painter()
            .filter(|_| self.icons().is_drawn_as_images())
    }

    fn can_draw_image_icons(&self) -> bool {
        self.row_icon_painter().is_some()
    }

    pub(crate) fn offered_choices(&self, setting: Setting) -> Vec<&'static str> {
        let mut choices = setting.choices();

        if setting == Setting::Icons && !self.can_draw_image_icons() {
            choices.truncate(IconSet::Original as usize);
        }

        choices
    }

    pub(crate) fn apply_picture_setting(&mut self) {
        let painter = self.painter.clone().filter(|_| self.settings.images);
        if painter.is_some() != self.pictures.are_shown() {
            self.pictures.paint_with(painter);
        }
    }

    pub(crate) fn quit(&mut self) {
        self.quit = true;
    }

    pub(crate) fn fit_to(&mut self, columns: u16) {
        if self.frame_columns != columns {
            self.frame_columns = columns;
            self.pictures.forget_which_were_shown_empty();
        }
    }

    pub(crate) fn ask_for_pictures(&mut self) {
        let Some(painter) = self.pictures.painter().cloned() else {
            return;
        };
        let asked = self.pictures.take_asked();
        self.worker_requests
            .extend(asked.into_iter().map(|key| WorkerRequest::Picture {
                key,
                painter: painter.clone(),
            }));
    }

    pub(crate) fn next_generation(&mut self) -> u64 {
        self.generations += 1;

        self.generations
    }

    pub(crate) fn icons(&self) -> IconSet {
        let images_by_default = self.settings.images && self.can_draw_image_icons();

        self.settings.icons.unwrap_or(if images_by_default {
            IconSet::Original
        } else {
            IconSet::Emoji
        })
    }

    pub(crate) fn glyphed(&self, glyph: &str, text: &str) -> String {
        if self.icons().has_pictures() {
            format!("{glyph} {text}")
        } else {
            text.to_owned()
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

    pub(crate) fn save_settings(&mut self) {
        let Some(file) = &self.settings_file else {
            return;
        };
        if let Err(error) = self.settings.save(file) {
            let problem = format!("settings not saved: {error}");
            self.complain(problem);
        }
    }
}
