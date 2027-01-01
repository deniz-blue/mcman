use mcman_edit::{AllowedValue, Entry, EntryId, InsertionPoint};
use mcman_editing::addable::addable_kind;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};

use super::{
    behaviour::{AfterReload, DrawFromTheApp, HasKeyTable, PageBehaviour, PanelShows, Popup},
    keys::{KeyTable, PageKey, ENTER, ESCAPE_KEY},
    requests::PageRequest,
    Page,
};
use crate::{
    app::{
        crumbs::Crumb,
        movement::Movable,
        new_node::{variants_of, ADDON},
        pack::KnownPack,
        ui::Ui,
        App, MenuKey,
    },
    icons::Icon,
    view::{
        controls::underlining,
        popup::{Menu, MenuRow},
        tinted, tree_layout,
    },
};

mod choices;

pub(crate) use choices::MenuChoice;
use choices::ADDON_CHOICE;

pub struct AddMenu {
    pub container: EntryId,
    pub place: InsertionPoint,
    pub choices: Vec<MenuChoice>,
    pub selected: usize,
}

impl HasKeyTable for AddMenu {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |_, _, _| Some("choose"),
            run: None,
        },
        PageKey {
            shortcuts: ESCAPE_KEY,
            words: |_, _, _| Some("close"),
            run: None,
        },
    ]);

    fn press_unlisted(&mut self, key: KeyEvent, _pack: &KnownPack) -> Option<PageRequest> {
        match MenuKey::of(key.code) {
            Some(MenuKey::Leave) => Some(PageRequest::Back),
            Some(MenuKey::Choose) => Some(self.choose()),
            None => {
                self.selected = self
                    .choices
                    .iter()
                    .position(|choice| choice.letter.map(KeyCode::Char) == Some(key.code))?;

                Some(self.choose())
            }
        }
    }
}

impl AddMenu {
    fn choose(&self) -> PageRequest {
        match self.choices.get(self.selected) {
            None => PageRequest::Nothing,
            Some(&choice) => PageRequest::ChooseFromTheAddMenu {
                choice,
                container: self.container.clone(),
                place: self.place.clone(),
            },
        }
    }

    fn menu(&self, ui: &Ui) -> Menu {
        let icons = ui.icons();
        let drawn = |icon: Option<Icon>| {
            icon.filter(|_| icons.has_pictures())
                .map_or_else(Span::default, |icon| {
                    Span::styled(icons.icon(icon), tinted(ui, icon))
                })
        };
        let rows = self
            .choices
            .iter()
            .map(|choice| MenuRow {
                icons: vec![drawn(Some(choice.icon)), drawn(choice.logo)],
                label: Line::from(underlining(choice.label, choice.letter, Style::new())),
                note: Span::styled(choice.words, ui.colors.dim),
            })
            .collect();

        Menu::fitting(rows, Some(self.selected))
    }
}

impl App {
    pub(crate) fn add_at_cursor(&mut self) {
        let (container, place) = self.tree.place_of_a_new_node(&self.pack);
        let menu = AddMenu::of_nodes(&self.pack, container, place);

        if menu.choices.iter().all(|kind| kind.node == ADDON) {
            return self.choose_a_source();
        }
        self.open_page(Page::AddMenu(Box::new(menu)));
    }

    pub(crate) fn choose_a_source(&mut self) {
        let (container, place) = self.tree.place_of_a_new_node(&self.pack);
        let container = container.clone();
        if let Some((_, variants)) = variants_of(ADDON) {
            self.ask_which_variant(ADDON_CHOICE, &variants, &container, place);
        }
    }

    pub(crate) fn add_menu(&self) -> Option<&AddMenu> {
        match self.page()? {
            Page::AddMenu(menu) => Some(menu),
            _ => None,
        }
    }

    pub(crate) fn add_chosen(
        &mut self,
        choice: MenuChoice,
        container: &EntryId,
        place: InsertionPoint,
    ) {
        let chosen_source = choice.variant.filter(|_| choice.node == ADDON);
        if let Some(source) = chosen_source.and_then(addable_kind) {
            return self.start_adding(source);
        }
        self.back();

        let Some(container) = self.pack.entry_by_id(container) else {
            return;
        };
        match (choice.variant, variants_of(choice.node)) {
            (None, Some((_, variants))) => {
                self.ask_which_variant(choice, &variants, &container, place);
            }
            _ => self.add_node(choice, &container, place),
        }
    }

    fn ask_which_variant(
        &mut self,
        kind: MenuChoice,
        variants: &[AllowedValue],
        container: &Entry,
        place: InsertionPoint,
    ) {
        let menu = AddMenu::of_variants(self, kind, variants, container, place);
        self.open_page(Page::AddMenu(Box::new(menu)));
    }
}

impl PageBehaviour for AddMenu {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::List {
            length: self.choices.len(),
            selected: &mut self.selected,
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

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(self.choose())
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
            place: |app, area, anchor| {
                let menu = app.add_menu().map(|page| page.menu(&app.ui));

                menu.map_or_else(Rect::default, |menu| menu.place(area, anchor))
            },
            draw: |frame, place, app| {
                if let Some(menu) = app.add_menu().map(|page| page.menu(&app.ui)) {
                    menu.draw(frame, place, app);
                }
            },
        })
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Closes
    }
}
