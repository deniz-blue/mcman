use std::path::PathBuf;

use mcman_ops::editing::PackFile;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use tui_input::{backend::crossterm::EventHandler, Input};

use crate::{
    app::{can_be_renamed, is_a_client_target, keys::moved, App, Page},
    icons::Icon,
    worker::Command,
};

pub(crate) struct Shortcut {
    pub shown: &'static str,
    code: KeyCode,
    modifiers: KeyModifiers,
}

impl Shortcut {
    const fn of(shown: &'static str, code: KeyCode) -> Self {
        Self {
            shown,
            code,
            modifiers: KeyModifiers::NONE,
        }
    }

    const fn letter(shown: &'static str, letter: char) -> Self {
        Self::of(shown, KeyCode::Char(letter))
    }

    const fn with(shown: &'static str, modifiers: KeyModifiers, code: KeyCode) -> Self {
        Self {
            shown,
            code,
            modifiers,
        }
    }

    fn is_pressed_by(&self, key: KeyEvent) -> bool {
        let held = match key.code {
            KeyCode::Char(_) => key.modifiers - KeyModifiers::SHIFT,
            _ => key.modifiers,
        };

        key.code == self.code && held == self.modifiers
    }
}

enum AllowedWhile {
    Anything,
    CarryingARow,
    Idle,
}

pub(crate) struct UserCommand {
    pub name: &'static str,
    pub icon: Icon,
    pub shortcuts: &'static [Shortcut],
    allowed_while: AllowedWhile,
    applies: fn(&App) -> bool,
    run: fn(&mut App),
}

impl UserCommand {
    const fn new(
        name: &'static str,
        icon: Icon,
        shortcuts: &'static [Shortcut],
        applies: fn(&App) -> bool,
        run: fn(&mut App),
    ) -> Self {
        Self {
            name,
            icon,
            shortcuts,
            allowed_while: AllowedWhile::Idle,
            applies,
            run,
        }
    }

    const fn allowed_while(mut self, allowed_while: AllowedWhile) -> Self {
        self.allowed_while = allowed_while;

        self
    }

    pub fn on_key(key: KeyEvent) -> Option<&'static Self> {
        COMMANDS.iter().find(|command| {
            command
                .shortcuts
                .iter()
                .any(|shortcut| shortcut.is_pressed_by(key))
        })
    }

    fn is_allowed(&self, app: &App) -> bool {
        match self.allowed_while {
            AllowedWhile::Anything => true,
            AllowedWhile::CarryingARow => app.busy.is_none(),
            AllowedWhile::Idle => app.busy.is_none() && app.held.is_none(),
        }
    }

    pub fn run_if_allowed(&self, app: &mut App) {
        if self.is_allowed(app) {
            (self.run)(app);
        }
    }
}

pub(crate) static COMMANDS: &[UserCommand] = &[
    UserCommand::new(
        "Add",
        Icon::Add,
        &[Shortcut::letter("a", 'a'), Shortcut::letter("+", '+')],
        |_| true,
        App::add_at_cursor,
    ),
    UserCommand::new(
        "Add addon",
        Icon::Box,
        &[Shortcut::letter("A", 'A')],
        |_| true,
        App::start_adding,
    ),
    UserCommand::new(
        "Edit",
        Icon::Script,
        &[
            Shortcut::letter("e", 'e'),
            Shortcut::of("tab", KeyCode::Tab),
        ],
        |app| app.current().is_some(),
        App::open_row,
    ),
    UserCommand::new(
        "Rename",
        Icon::Meta,
        &[
            Shortcut::of("F2", KeyCode::F(2)),
            Shortcut::letter("r", 'r'),
        ],
        |app| app.current().is_some_and(can_be_renamed),
        App::rename_at_cursor,
    ),
    UserCommand::new(
        "Move",
        Icon::Held,
        &[Shortcut::letter("m", 'm')],
        |app| app.current().is_some_and(|entry| entry.actions.relocate),
        App::pick_up,
    ),
    UserCommand::new(
        "Move up",
        Icon::Held,
        &[Shortcut::with("alt+up", KeyModifiers::ALT, KeyCode::Up)],
        |app| app.can_nudge(true),
        |app| app.nudge(true),
    ),
    UserCommand::new(
        "Move down",
        Icon::Held,
        &[Shortcut::with("alt+down", KeyModifiers::ALT, KeyCode::Down)],
        |app| app.can_nudge(false),
        |app| app.nudge(false),
    ),
    UserCommand::new(
        "Side",
        Icon::Client,
        &[Shortcut::letter("s", 's')],
        |app| !app.chosen_with_a_side().is_empty() && !app.document.side_choices().is_empty(),
        App::pick_side,
    ),
    UserCommand::new(
        "Update",
        Icon::Update,
        &[Shortcut::letter("u", 'u')],
        |app| {
            let updatable = app.updatable();

            app.chosen().iter().any(|id| updatable.contains(id))
        },
        App::update,
    ),
    UserCommand::new(
        "Update all",
        Icon::Update,
        &[],
        |app| !app.updatable().is_empty(),
        App::update_all,
    ),
    UserCommand::new(
        "Remove",
        Icon::Remove,
        &[
            Shortcut::of("del", KeyCode::Delete),
            Shortcut::letter("d", 'd'),
        ],
        |app| !app.marks.is_empty() || app.current().is_some_and(|entry| entry.actions.remove),
        App::remove,
    ),
    UserCommand::new(
        "Mark",
        Icon::Marked,
        &[Shortcut::letter("space", ' ')],
        |app| app.current().is_some_and(|entry| entry.actions.remove),
        App::toggle_mark,
    ),
    UserCommand::new(
        "Build",
        Icon::Build,
        &[Shortcut::letter("b", 'b')],
        |app| app.target_under_the_cursor().is_some(),
        App::build_the_target,
    ),
    UserCommand::new(
        "Play",
        Icon::PrismLauncher,
        &[Shortcut::letter("p", 'p')],
        |app| {
            app.target_under_the_cursor()
                .is_some_and(|target| is_a_client_target(&target))
        },
        App::play_the_target,
    ),
    UserCommand::new(
        "Check",
        Icon::Run,
        &[],
        |app| matches!(app.file, PackFile::Manifest(_)),
        App::check_the_pack,
    ),
    UserCommand::new(
        "Open target folder",
        Icon::FolderOpen,
        &[],
        |app| app.folder_of_the_target().is_some(),
        App::open_the_target_folder,
    ),
    UserCommand::new(
        "Save",
        Icon::Save,
        &[
            Shortcut::with("ctrl+s", KeyModifiers::CONTROL, KeyCode::Char('s')),
            Shortcut::letter("w", 'w'),
        ],
        App::is_unsaved,
        App::save,
    ),
    UserCommand::new(
        "Undo",
        Icon::Undo,
        &[Shortcut::with(
            "ctrl+z",
            KeyModifiers::CONTROL,
            KeyCode::Char('z'),
        )],
        |app| !app.history.is_empty(),
        App::undo,
    ),
    UserCommand::new(
        "Reload from disk",
        Icon::Overwrite,
        &[],
        |app| !app.is_unsaved(),
        App::reload_from_disk,
    ),
    UserCommand::new(
        "Open manifest in editor",
        Icon::Pack,
        &[],
        |app| !app.is_unsaved(),
        App::edit_the_manifest,
    ),
    UserCommand::new(
        "Find",
        Icon::Details,
        &[Shortcut::letter("/", '/')],
        |_| true,
        |app| app.typing_filter = true,
    )
    .allowed_while(AllowedWhile::CarryingARow),
    UserCommand::new(
        "Fold all",
        Icon::Closed,
        &[Shortcut::letter("-", '-')],
        |app| app.can_fold_any(&app.folders()),
        |app| app.fold(&app.folders()),
    ),
    UserCommand::new(
        "Unfold all",
        Icon::Opened,
        &[Shortcut::letter("=", '=')],
        |app| app.can_unfold_any(&app.folders()),
        |app| app.unfold(&app.folders()),
    ),
    UserCommand::new(
        "Fold others",
        Icon::Closed,
        &[],
        |app| app.can_fold_any(&app.folders_beside_the_cursor()),
        |app| app.fold(&app.folders_beside_the_cursor()),
    ),
    UserCommand::new(
        "Settings",
        Icon::Settings,
        &[Shortcut::letter(",", ',')],
        |_| true,
        |app| app.open_page(Page::Settings { selected: 0 }),
    )
    .allowed_while(AllowedWhile::Anything),
    UserCommand::new(
        "Keys",
        Icon::Unknown,
        &[Shortcut::letter("?", '?')],
        |_| true,
        |app| app.open_page(Page::Help { scroll: 0 }),
    )
    .allowed_while(AllowedWhile::Anything),
    UserCommand::new(
        "Quit",
        Icon::Quit,
        &[Shortcut::letter("q", 'q')],
        |_| true,
        App::ask_to_quit,
    )
    .allowed_while(AllowedWhile::Anything),
];

const PALETTE: [Shortcut; 2] = [
    Shortcut::letter(":", ':'),
    Shortcut::with("ctrl+p", KeyModifiers::CONTROL, KeyCode::Char('p')),
];

pub(crate) fn opens_the_palette(key: KeyEvent) -> bool {
    PALETTE.iter().any(|shortcut| shortcut.is_pressed_by(key))
}

pub struct Palette {
    pub(crate) input: Input,
    offered: Vec<&'static UserCommand>,
    pub(crate) selected: usize,
}

impl Palette {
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
    pub(crate) fn open_palette(&mut self) {
        let offered = COMMANDS
            .iter()
            .filter(|command| command.is_allowed(self) && (command.applies)(self))
            .collect();

        self.open_page(Page::Commands(Palette {
            input: Input::default(),
            offered,
            selected: 0,
        }));
    }

    pub(crate) fn palette(&self) -> Option<&Palette> {
        match self.page() {
            Page::Commands(palette) => Some(palette),
            _ => None,
        }
    }

    pub(crate) fn run_chosen_command(&mut self) {
        let chosen = self
            .palette()
            .and_then(|palette| palette.shown().get(palette.selected).copied());

        if let Some(command) = chosen {
            self.back();
            command.run_if_allowed(self);
        }
    }

    pub(crate) fn on_palette_key(&mut self, key: KeyEvent) {
        let page_rows = self.page_rows;
        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Backspace
                if self
                    .palette()
                    .is_some_and(|palette| palette.input.value().is_empty()) =>
            {
                self.back();
            }
            KeyCode::Enter => self.run_chosen_command(),
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown => {
                if let Some(Page::Commands(palette)) = self.page_mut() {
                    let count = palette.shown().len();
                    palette.selected = moved(palette.selected, key.code, count, page_rows);
                }
            }
            _ => {
                if let Some(Page::Commands(palette)) = self.page_mut() {
                    let changed = palette.input.handle_event(&Event::Key(key));
                    if changed.is_some_and(|changed| changed.value) {
                        palette.selected = 0;
                    }
                }
            }
        }
    }

    pub(crate) fn folder_of_the_target(&self) -> Option<PathBuf> {
        let target = self.target_under_the_cursor()?;
        let written = target
            .field("path")
            .and_then(|field| field.value.as_ref().or(field.default.as_ref()));
        let folder = self.root().join(written.map_or("./", String::as_str));

        folder.is_dir().then_some(folder)
    }

    pub(crate) fn open_the_target_folder(&mut self) {
        let folder = self.folder_of_the_target();
        self.open_folder(folder);
    }

    pub(crate) fn edit_the_manifest(&mut self) {
        self.wants_editor = Some(self.file_path().to_owned());
    }

    pub(crate) fn reload_from_disk(&mut self) {
        self.busy = Some("reloading");
        self.commands.push(Command::Reload(self.file.clone()));
    }
}
