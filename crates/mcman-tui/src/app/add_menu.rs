use std::collections::HashSet;

use mcman_edit::{AllowedValue, Entry, EntryId, InsertionPoint, Item};
use mcman_editing::addable::addable_kind;
use mcman_model::{
    manifest::{Line, TargetType},
    platform::PlatformKind,
    project_kind::ProjectKind,
};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};

use crate::{
    app::{
        crumbs::Crumb,
        movement::Movable,
        new_node::{logo_of_variant, variants_of, ADDON},
        pack::KnownPack,
        pages::{
            AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, PanelShows, Popup,
        },
        ui::Ui,
        App, MenuKey, Page,
    },
    icons::Icon,
    view::{add_menu, footer::Hints, tree_layout},
};

#[derive(Clone, Copy)]
pub struct MenuChoice {
    pub node: &'static str,
    pub variant: Option<&'static str>,
    pub icon: Icon,
    pub logo: Option<Icon>,
    pub label: &'static str,
    pub words: &'static str,
    pub letter: Option<char>,
}

impl MenuChoice {
    const fn of_node(
        node: &'static str,
        label: &'static str,
        icon: Icon,
        letter: char,
        words: &'static str,
    ) -> Self {
        Self {
            node,
            variant: None,
            icon,
            logo: None,
            label,
            words,
            letter: Some(letter),
        }
    }
}

const ADDON_CHOICE: MenuChoice = MenuChoice::of_node(
    ADDON,
    "addon",
    Icon::Box,
    'a',
    "mod, plugin, resource pack, config…",
);

const KINDS: [MenuChoice; 6] = [
    ADDON_CHOICE,
    MenuChoice::of_node(
        "dir",
        "folder",
        Icon::FolderClosed,
        'f',
        "mods, config, resourcepacks…",
    ),
    MenuChoice::of_node(
        "group",
        "group",
        Icon::Group,
        'g',
        "its own targets and platforms",
    ),
    MenuChoice::of_node(
        "target",
        "target",
        Icon::Target,
        't',
        "server, client, mrpack, packwiz…",
    ),
    MenuChoice::of_node(
        "platform",
        "platform",
        Icon::Platform,
        'p',
        "NeoForge, Fabric, Paper…",
    ),
    MenuChoice::of_node("include", "include", Icon::Include, 'i', "another modpack"),
];

pub struct AddMenu {
    pub container: EntryId,
    pub place: InsertionPoint,
    pub choices: Vec<MenuChoice>,
    pub selected: usize,
}

impl App {
    pub(crate) fn add_at_cursor(&mut self) {
        let (container, place) = self.place_of_a_new_node();
        let takes = self.pack.document.takes(container);
        let choices: Vec<MenuChoice> = KINDS
            .iter()
            .filter(|kind| takes.contains(&kind.node))
            .copied()
            .collect();

        if choices.iter().all(|kind| kind.node == ADDON) {
            return self.choose_a_source();
        }
        let container = container.id.clone();
        self.open_page(Page::AddMenu(Box::new(AddMenu {
            container,
            place,
            choices,
            selected: 0,
        })));
    }

    pub(crate) fn choose_a_source(&mut self) {
        let (container, place) = self.place_of_a_new_node();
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

    fn on_add_menu_key(&mut self, key: KeyEvent) {
        match MenuKey::of(key.code) {
            Some(MenuKey::Leave) => self.back(),
            Some(MenuKey::Choose) => self.add_chosen(),
            None => {
                let Some(menu) = self.add_menu() else {
                    return;
                };
                let lettered = menu
                    .choices
                    .iter()
                    .position(|choice| choice.letter.map(KeyCode::Char) == Some(key.code));
                match lettered {
                    Some(index) => {
                        self.select(index);
                        self.add_chosen();
                    }
                    None => self.move_by_key(key.code),
                }
            }
        }
    }

    fn add_chosen(&mut self) {
        let Some(menu) = self.add_menu() else {
            return;
        };
        let Some(choice) = menu.choices.get(menu.selected).copied() else {
            return;
        };
        let (container, place) = (menu.container.clone(), menu.place.clone());
        let chosen_source = choice.variant.filter(|_| choice.node == ADDON);
        if let Some(source) = chosen_source.and_then(addable_kind) {
            return self.start_adding(source);
        }
        self.back();

        let Some(container) = self.pack.entry_by_id(&container) else {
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
        let node = kind.node;
        let declared = match node {
            "platform" => AddMenu::platforms_above_and_below(&self.pack, container),
            _ => HashSet::new(),
        };
        let offered: Vec<&AllowedValue> = match node {
            ADDON => self
                .sources_offered()
                .into_iter()
                .filter_map(|source| {
                    let name = source.type_name();

                    variants.iter().find(|variant| variant.name == name)
                })
                .collect(),
            _ => variants
                .iter()
                .filter(|variant| !declared.contains(variant.name))
                .collect(),
        };
        let choices: Vec<MenuChoice> = offered
            .into_iter()
            .map(|variant| MenuChoice {
                variant: Some(variant.name),
                logo: logo_of_variant(node, variant.name),
                label: variant.name,
                words: "",
                letter: None,
                ..kind
            })
            .collect();
        let usual = self.usual_variant(node, container);
        let selected = choices
            .iter()
            .position(|choice| choice.variant == Some(usual))
            .unwrap_or_default();

        self.open_page(Page::AddMenu(Box::new(AddMenu {
            container: container.id.clone(),
            place,
            choices,
            selected,
        })));
    }

    fn usual_variant(&self, node: &str, container: &Entry) -> &'static str {
        let header = self.pack.header_of(Some(container));
        let serves_plugins = ProjectKind::in_folder("", &header.loaders) == ProjectKind::Plugin;
        let has_a_client = self
            .pack
            .header
            .targets
            .iter()
            .any(|one| one.kind == TargetType::Client);

        match node {
            ADDON => self.ui.settings.add_from.type_name(),
            "target" if serves_plugins || has_a_client => "server",
            "target" => "client",
            "platform" if header.minecraft().is_none() => PlatformKind::Minecraft.type_name(),
            "platform" if header.platform_names().is_empty() => PlatformKind::NeoForge.type_name(),
            "platform" => PlatformKind::Fabric.type_name(),
            _ => "packwiz",
        }
    }
}

impl AddMenu {
    fn platforms_above_and_below<'a>(pack: &'a KnownPack, container: &Entry) -> HashSet<&'a str> {
        let above = Entry::lineage(&pack.entries, &container.id).unwrap_or_default();
        let mut found: Vec<&Entry> = std::iter::once(&pack.entries)
            .chain(above.iter().map(|holder| &holder.children))
            .flatten()
            .collect();
        let inside = above
            .last()
            .map_or(&pack.entries, |holder| &holder.children);
        found.extend(Entry::walk(inside));

        found
            .into_iter()
            .filter(|entry| matches!(entry.item, Item::Line(Line::Platform(_))))
            .map(|entry| entry.name.as_str())
            .collect()
    }
}

impl PageKeys for AddMenu {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_add_menu_key(key)))
    }

    fn footer_hints(&self, _app: &App, hints: &mut Hints) {
        hints.enter_and_esc("choose", "close");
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
        Some(PageRequest::in_app(App::add_chosen))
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
            place: add_menu::place,
            draw: add_menu::draw,
        })
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Closes
    }
}
