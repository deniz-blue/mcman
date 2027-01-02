use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    Frame,
};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::{
    app::{
        commands::{Shortcut, UserCommand, COMMANDS},
        crumbs::Crumb,
        movement::Movable,
        pack::KnownPack,
        pages::{
            DrawFromTheApp, HasKeyTable, KeyTable, PageBehaviour, PageKey, PageRequest, PanelShows,
            Popup, ENTER, ESCAPE_KEY,
        },
        ui::Ui,
        App, Page,
    },
    view::{command_palette, tree_layout},
};

const OPENED_BY: [Shortcut; 2] = [
    Shortcut::letter(":", ':'),
    Shortcut::with("ctrl+p", KeyModifiers::CONTROL, KeyCode::Char('p')),
];

pub struct CommandPalette {
    pub(crate) input: Input,
    offered: Vec<&'static UserCommand>,
    pub(crate) selected: usize,
}

impl CommandPalette {
    pub(crate) fn is_opened_by(key: KeyEvent) -> bool {
        OPENED_BY.iter().any(|shortcut| shortcut.is_pressed_by(key))
    }

    pub(crate) fn shown(&self) -> Vec<&'static UserCommand> {
        let typed = self.input.value().to_lowercase();

        self.offered
            .iter()
            .filter(|command| command.name.to_lowercase().contains(&typed))
            .copied()
            .collect()
    }

    fn run_chosen(&self) -> PageRequest {
        self.shown()
            .get(self.selected)
            .map_or(PageRequest::Nothing, |command| {
                PageRequest::BackAndRun(command)
            })
    }
}

impl App {
    pub(crate) fn open_command_palette(&mut self) {
        let offered = COMMANDS
            .iter()
            .filter(|command| command.is_offered_on_the_tree(self))
            .collect();

        self.open_page(Page::CommandPalette(Box::new(CommandPalette {
            input: Input::default(),
            offered,
            selected: 0,
        })));
    }

    pub(crate) fn command_palette(&self) -> Option<&CommandPalette> {
        match self.page()? {
            Page::CommandPalette(palette) => Some(palette),
            _ => None,
        }
    }
}

impl HasKeyTable for CommandPalette {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |_, _, _| Some("run"),
            run: Some(|palette, _, _| palette.run_chosen()),
        },
        PageKey {
            shortcuts: ESCAPE_KEY,
            words: |_, _, _| Some("close"),
            run: Some(|_, _, _| PageRequest::Back),
        },
    ]);

    fn press_unlisted(&mut self, key: KeyEvent, _pack: &KnownPack) -> Option<PageRequest> {
        match key.code {
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => None,
            KeyCode::Backspace if self.input.value().is_empty() => Some(PageRequest::Back),
            _ => {
                let changed = self.input.handle_event(&Event::Key(key));
                if changed.is_some_and(|changed| changed.value) {
                    self.selected = 0;
                }

                Some(PageRequest::Nothing)
            }
        }
    }
}

impl PageBehaviour for CommandPalette {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = self.shown().len();

        Some(Movable::List {
            selected: &mut self.selected,
            length,
        })
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(tree_layout::draw)
    }

    fn add_crumbs(&self, _app: &App, _depth: usize, _crumbs: &mut Vec<Crumb>) {}

    fn text_input(&mut self) -> Option<&mut Input> {
        Some(&mut self.input)
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        self.selected = 0;

        None
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(self.run_chosen())
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth == 0
    }

    fn panel_shows(&self) -> PanelShows {
        PanelShows::EntryUnderCursor
    }

    fn popup(&self) -> Option<Popup> {
        Some(Popup {
            place: |app, area, _| command_palette::place(app, area),
            draw: command_palette::draw,
        })
    }
}
