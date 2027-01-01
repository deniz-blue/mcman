use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    Frame,
};
use tui_input::Input;

use crate::{
    app::{
        commands::{Shortcut, UserCommand, COMMANDS},
        crumbs::Crumb,
        movement::Movable,
        pack::KnownPack,
        pages::{DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, PanelShows, Popup},
        ui::Ui,
        App, Page,
    },
    view::{command_palette, footer::Hints, tree_layout},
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

    fn run_chosen_command(&mut self) {
        let chosen = self
            .command_palette()
            .and_then(|palette| palette.shown().get(palette.selected).copied());

        if let Some(command) = chosen {
            self.back();
            command.run_if_allowed(self);
        }
    }

    fn on_command_palette_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Backspace
                if self
                    .command_palette()
                    .is_some_and(|palette| palette.input.value().is_empty()) =>
            {
                self.back();
            }
            KeyCode::Enter => self.run_chosen_command(),
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                self.move_by_key(key.code);
            }
            _ => self.type_into_focused_input(key),
        }
    }
}

impl PageKeys for CommandPalette {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| {
            app.on_command_palette_key(key)
        }))
    }

    fn footer_hints(&self, _app: &App, hints: &mut Hints) {
        hints.enter_and_esc("run", "close");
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
        Some(PageRequest::in_app(App::run_chosen_command))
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
