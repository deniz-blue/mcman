use std::path::PathBuf;

use mcman_edit::Entry;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    Frame,
};
use tui_input::Input;

use crate::{
    app::{
        crumbs::Crumb,
        is_a_client_target,
        movement::Movable,
        pack::KnownPack,
        pages::{DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, PanelShows, Popup},
        ui::Ui,
        App, DestinationPage, HelpPage, Page, SettingsPage,
    },
    icons::Icon,
    view::{commands, footer::Hints, tree_layout},
    worker::WorkerRequest,
};

#[derive(Clone, Copy)]
pub(crate) enum Screen<'a> {
    Tree,
    EntryPage(&'a Entry),
}

impl Screen<'_> {
    pub(crate) fn entry(self, app: &App) -> Option<Entry> {
        match self {
            Self::Tree => app.current().cloned(),
            Self::EntryPage(entry) => Some(entry.clone()),
        }
    }
}

pub(crate) struct Shortcut {
    pub shown: &'static str,
    code: KeyCode,
    modifiers: KeyModifiers,
}

impl Shortcut {
    pub(crate) const fn of(shown: &'static str, code: KeyCode) -> Self {
        Self {
            shown,
            code,
            modifiers: KeyModifiers::NONE,
        }
    }

    pub(crate) const fn letter(shown: &'static str, letter: char) -> Self {
        Self::of(shown, KeyCode::Char(letter))
    }

    pub(crate) const fn with(shown: &'static str, modifiers: KeyModifiers, code: KeyCode) -> Self {
        Self {
            shown,
            code,
            modifiers,
        }
    }

    pub fn is_a_character(&self) -> bool {
        matches!(self.code, KeyCode::Char(_))
    }

    pub fn has_modifiers(&self) -> bool {
        !self.modifiers.is_empty()
    }

    pub fn matches_ignoring_extra_modifiers(&self, key: KeyEvent) -> bool {
        self.code == key.code && key.modifiers.contains(self.modifiers)
    }

    pub fn press(&self) -> KeyEvent {
        KeyEvent::new(self.code, self.modifiers)
    }

    fn typed_letter(&self) -> Option<char> {
        match self.code {
            KeyCode::Char(letter) if self.modifiers.is_empty() && letter.is_ascii_lowercase() => {
                Some(letter)
            }
            _ => None,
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
    applies: fn(&App, Screen) -> bool,
    in_the_footer_if: fn(&App) -> bool,
    run: fn(&mut App, Screen),
}

impl UserCommand {
    const fn new(
        name: &'static str,
        icon: Icon,
        shortcuts: &'static [Shortcut],
        applies: fn(&App, Screen) -> bool,
        run: fn(&mut App, Screen),
    ) -> Self {
        Self {
            name,
            icon,
            shortcuts,
            allowed_while: AllowedWhile::Idle,
            applies,
            in_the_footer_if: |_| true,
            run,
        }
    }

    const fn allowed_while(mut self, allowed_while: AllowedWhile) -> Self {
        self.allowed_while = allowed_while;

        self
    }

    const fn in_the_footer_if(mut self, in_the_footer_if: fn(&App) -> bool) -> Self {
        self.in_the_footer_if = in_the_footer_if;

        self
    }

    pub fn letter(&self) -> Option<char> {
        self.shortcuts.iter().find_map(Shortcut::typed_letter)
    }

    pub fn on_key<'a>(
        commands: impl IntoIterator<Item = &'a Self>,
        key: KeyEvent,
    ) -> Option<&'a Self> {
        commands.into_iter().find(|command| {
            command
                .shortcuts
                .iter()
                .any(|shortcut| shortcut.is_pressed_by(key))
        })
    }

    fn is_allowed(&self, app: &App) -> bool {
        match self.allowed_while {
            AllowedWhile::Anything => true,
            AllowedWhile::CarryingARow => app.jobs.busy.is_none(),
            AllowedWhile::Idle => app.jobs.busy.is_none() && app.tree.held.is_none(),
        }
    }

    pub fn run_if_allowed(&self, app: &mut App) {
        if self.is_allowed(app) {
            self.run(app, Screen::Tree);
        }
    }

    pub fn run(&self, app: &mut App, screen: Screen) {
        (self.run)(app, screen);
    }

    pub fn is_in_the_footer(&self, app: &App, screen: Screen) -> bool {
        (self.in_the_footer_if)(app) && (self.applies)(app, screen)
    }
}

pub(crate) const ADD: UserCommand = UserCommand::new(
    "Add",
    Icon::Add,
    &[Shortcut::letter("a", 'a'), Shortcut::letter("+", '+')],
    |_, _| true,
    |app, _| app.add_at_cursor(),
);

pub(crate) const EDIT: UserCommand = UserCommand::new(
    "Edit",
    Icon::Script,
    &[
        Shortcut::letter("e", 'e'),
        Shortcut::of("tab", KeyCode::Tab),
    ],
    |app, _| app.current().is_some(),
    |app, _| app.open_row(),
)
.in_the_footer_if(|app| {
    app.current()
        .is_some_and(|entry| app.pack.can_fold(entry) && app.pack.has_its_own_page(entry))
});

pub(crate) const RENAME: UserCommand = UserCommand::new(
    "Rename",
    Icon::Meta,
    &[
        Shortcut::of("F2", KeyCode::F(2)),
        Shortcut::letter("r", 'r'),
    ],
    |app, screen| {
        screen
            .entry(app)
            .is_some_and(|entry| app.pack.name_field(&entry).is_some())
    },
    App::rename,
);

pub(crate) const MOVE: UserCommand = UserCommand::new(
    "Move",
    Icon::Held,
    &[Shortcut::letter("m", 'm')],
    |app, screen| match screen {
        Screen::Tree => app
            .current()
            .is_some_and(|entry| app.pack.document.actions(entry).relocate),
        Screen::EntryPage(entry) => DestinationPage::can_move(&app.pack, entry),
    },
    |app, screen| match screen {
        Screen::Tree => app.pick_up(),
        Screen::EntryPage(entry) => app.choose_new_folder(entry),
    },
);

pub(crate) const SIDE: UserCommand = UserCommand::new(
    "Side",
    Icon::Client,
    &[Shortcut::letter("s", 's')],
    |app, screen| {
        !app.chosen_with_a_side(screen).is_empty() && !app.pack.document.side_choices().is_empty()
    },
    App::pick_side,
)
.in_the_footer_if(|app| !app.tree.marks.is_empty());

pub(crate) const UPDATE: UserCommand = UserCommand::new(
    "Update",
    Icon::Update,
    &[Shortcut::letter("u", 'u')],
    |app, screen| !app.chosen_to_update(screen).is_empty(),
    App::update,
)
.in_the_footer_if(|app| !app.tree.marks.is_empty());

pub(crate) const SAVE: UserCommand = UserCommand::new(
    "Save",
    Icon::Save,
    &[
        Shortcut::with("ctrl+s", KeyModifiers::CONTROL, KeyCode::Char('s')),
        Shortcut::letter("w", 'w'),
    ],
    |app, _| app.is_unsaved(),
    |app, _| app.save_from_anywhere(),
);

pub(crate) const SAVE_AS: UserCommand = UserCommand::new(
    "Save as",
    Icon::Save,
    &[Shortcut::letter("S", 'S')],
    |app, _| !app.pack.is_browsing() && !app.pack.file.is_an_instance(),
    |app, _| app.save_as(),
);

pub(crate) const DELETE: UserCommand = UserCommand::new(
    "Delete",
    Icon::Remove,
    &[
        Shortcut::of("del", KeyCode::Delete),
        Shortcut::letter("d", 'd'),
    ],
    |app, screen| {
        matches!(screen, Screen::Tree) && !app.tree.marks.is_empty()
            || screen
                .entry(app)
                .is_some_and(|entry| app.pack.document.actions(&entry).remove)
    },
    App::remove,
);

pub(crate) const BUILD: UserCommand = UserCommand::new(
    "Build",
    Icon::Build,
    &[Shortcut::letter("b", 'b')],
    |app, screen| app.target_of(screen).is_some(),
    App::build,
);

pub(crate) const PLAY: UserCommand = UserCommand::new(
    "Play",
    Icon::PrismLauncher,
    &[Shortcut::letter("p", 'p')],
    |app, screen| {
        app.target_of(screen)
            .is_some_and(|target| is_a_client_target(&target))
    },
    App::play,
);

pub(crate) const KEYS: UserCommand = UserCommand::new(
    "Keys",
    Icon::Unknown,
    &[Shortcut::letter("?", '?')],
    |_, _| true,
    |app, _| app.open_page(Page::Help(Box::new(HelpPage::default()))),
)
.allowed_while(AllowedWhile::Anything);

pub(crate) const QUIT: UserCommand = UserCommand::new(
    "Quit",
    Icon::Quit,
    &[Shortcut::letter("q", 'q')],
    |_, _| true,
    |app, _| app.ask_to_quit(),
)
.allowed_while(AllowedWhile::Anything);

pub(crate) static COMMANDS: &[UserCommand] = &[
    ADD,
    UserCommand::new(
        "Add addon",
        Icon::Box,
        &[Shortcut::letter("A", 'A')],
        |_, _| true,
        |app, _| app.choose_a_source(),
    ),
    EDIT,
    RENAME,
    MOVE,
    UserCommand::new(
        "Move up",
        Icon::Held,
        &[Shortcut::with("alt+up", KeyModifiers::ALT, KeyCode::Up)],
        |app, _| app.can_nudge(true),
        |app, _| app.nudge(true),
    ),
    UserCommand::new(
        "Move down",
        Icon::Held,
        &[Shortcut::with("alt+down", KeyModifiers::ALT, KeyCode::Down)],
        |app, _| app.can_nudge(false),
        |app, _| app.nudge(false),
    ),
    SIDE,
    UPDATE,
    UserCommand::new(
        "Update all",
        Icon::Update,
        &[],
        |app, _| !app.is_choosing_the_pack() && !app.pack.updatable().is_empty(),
        |app, _| app.update_all(),
    ),
    DELETE,
    UserCommand::new(
        "Mark",
        Icon::Marked,
        &[Shortcut::letter("space", ' ')],
        |app, _| {
            app.current()
                .is_some_and(|entry| app.pack.document.actions(entry).remove)
        },
        |app, _| app.toggle_mark(),
    ),
    BUILD,
    PLAY,
    UserCommand::new(
        "Check",
        Icon::Run,
        &[],
        |app, _| app.pack.document.manifest().is_some(),
        |app, _| app.check_the_pack(),
    ),
    UserCommand::new(
        "Open target folder",
        Icon::FolderOpen,
        &[],
        |app, _| app.folder_of_the_target().is_some(),
        |app, _| app.open_the_target_folder(),
    ),
    SAVE,
    SAVE_AS,
    UserCommand::new(
        "Undo",
        Icon::Undo,
        &[Shortcut::with(
            "ctrl+z",
            KeyModifiers::CONTROL,
            KeyCode::Char('z'),
        )],
        |app, _| !app.pack.history.is_empty(),
        |app, _| app.undo(),
    ),
    UserCommand::new(
        "Reload from disk",
        Icon::Overwrite,
        &[],
        |app, _| !app.is_unsaved(),
        |app, _| app.reload_from_disk(),
    ),
    UserCommand::new(
        "Open manifest in editor",
        Icon::Pack,
        &[],
        |app, _| !app.is_unsaved() && app.pack.file.archive().is_none(),
        |app, _| app.edit_the_manifest(),
    ),
    UserCommand::new(
        "Find",
        Icon::Details,
        &[Shortcut::letter("/", '/')],
        |_, _| true,
        |app, _| app.tree.typing_filter = true,
    )
    .allowed_while(AllowedWhile::CarryingARow),
    UserCommand::new(
        "Fold all",
        Icon::Closed,
        &[Shortcut::letter("-", '-')],
        |app, _| app.tree.can_fold_any(&app.pack.folders()),
        |app, _| app.fold(&app.pack.folders()),
    ),
    UserCommand::new(
        "Unfold all",
        Icon::Opened,
        &[Shortcut::letter("=", '=')],
        |app, _| app.tree.can_unfold_any(&app.pack.folders()),
        |app, _| app.unfold(&app.pack.folders()),
    ),
    UserCommand::new(
        "Fold others",
        Icon::Closed,
        &[],
        |app, _| app.tree.can_fold_any(&app.folders_beside_the_cursor()),
        |app, _| app.fold(&app.folders_beside_the_cursor()),
    ),
    UserCommand::new(
        "Settings",
        Icon::Settings,
        &[Shortcut::letter(",", ',')],
        |_, _| true,
        |app, _| app.open_page(Page::Settings(Box::new(SettingsPage::default()))),
    )
    .allowed_while(AllowedWhile::Anything),
    KEYS,
    QUIT,
];

pub(crate) const ENTRY_PAGE_COMMANDS: [&UserCommand; 9] = [
    &DELETE, &RENAME, &SIDE, &MOVE, &UPDATE, &SAVE, &PLAY, &BUILD, &KEYS,
];
pub(crate) const TREE_FOOTER_COMMANDS: [&UserCommand; 9] = [
    &EDIT, &PLAY, &BUILD, &ADD, &UPDATE, &SIDE, &DELETE, &SAVE, &KEYS,
];
pub(crate) const ENTRY_PAGE_FOOTER_COMMANDS: [&UserCommand; 5] =
    [&DELETE, &PLAY, &BUILD, &SAVE, &KEYS];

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
            .filter(|command| command.is_allowed(self) && (command.applies)(self, Screen::Tree))
            .collect();

        self.open_page(Page::Commands(Box::new(Palette {
            input: Input::default(),
            offered,
            selected: 0,
        })));
    }

    pub(crate) fn palette(&self) -> Option<&Palette> {
        match self.page()? {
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
                self.move_by_key(key.code);
            }
            _ => self.type_into_focused_input(key),
        }
    }

    pub(crate) fn folder_of_the_target(&self) -> Option<PathBuf> {
        let target = self.target_of(Screen::Tree)?;
        let folder = self.pack.root().join(target.target()?.path.as_ref()?);

        folder.is_dir().then_some(folder)
    }

    pub(crate) fn open_the_target_folder(&mut self) {
        let folder = self.folder_of_the_target();
        self.ui.open_folder(folder);
    }

    pub(crate) fn edit_the_manifest(&mut self) {
        self.ui.to_open.in_editor = Some(self.pack.file_path().to_owned());
    }

    pub(crate) fn reload_from_disk(&mut self) {
        self.jobs.busy = Some("reloading");
        self.jobs.ask(WorkerRequest::Reload(self.pack.file.clone()));
    }
}

impl PageKeys for Palette {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_palette_key(key)))
    }

    fn footer_hints(&self, _app: &App, hints: &mut Hints) {
        hints.enter_and_esc("run", "close");
    }
}

impl PageBehaviour for Palette {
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
            place: |app, area, _| commands::place(app, area),
            draw: commands::draw,
        })
    }
}
