use std::collections::HashSet;

use kdl::KdlValue;
use mcman_edit::{
    kdl::blank_fields, AllowedValue, Edit, Entry, EntryField, EntryId, FieldKind, InsertionPoint,
    Item,
};
use mcman_editing::source_kind::SourceKind;
use mcman_model::manifest::Line;
use mcman_model::project_kind::ProjectKind;
use mcman_model::{manifest::TargetType, platform::PlatformKind};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};

use crate::{
    app::{
        crumbs::Crumb,
        movement::Movable,
        pack::KnownPack,
        pages::{
            AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest, PanelShows, Popup,
        },
        ui::Ui,
        App, Folder, NameToType, Page,
    },
    icons::Icon,
    view::{add_menu, addon_icon, footer::Hints, tree_layout},
};

const ADDON: &str = "use";
const BUILD_FOLDER: &str = "./build";
const NAMELESS_FOLDER: &str = "folder";

const MOD_PACK_FOLDERS: [(&str, &str); 8] = [
    ("mods", "mod jars"),
    ("config", "mod settings"),
    ("resourcepacks", "textures"),
    ("shaderpacks", "shaders"),
    ("datapacks", ""),
    ("defaultconfigs", "starting settings"),
    ("kubejs", "scripts"),
    ("kubejs/config", ""),
];

const PLUGIN_SERVER_FOLDERS: [(&str, &str); 3] = [
    ("plugins", "plugin jars"),
    ("config", "server settings"),
    ("world/datapacks", ""),
];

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

const fn kind(
    node: &'static str,
    label: &'static str,
    icon: Icon,
    letter: char,
    words: &'static str,
) -> MenuChoice {
    MenuChoice {
        node,
        variant: None,
        icon,
        logo: None,
        label,
        words,
        letter: Some(letter),
    }
}

const ADDON_CHOICE: MenuChoice = kind(
    ADDON,
    "addon",
    Icon::Box,
    'a',
    "mod, plugin, resource pack, config…",
);

const KINDS: [MenuChoice; 6] = [
    ADDON_CHOICE,
    kind(
        "dir",
        "folder",
        Icon::FolderClosed,
        'f',
        "mods, config, resourcepacks…",
    ),
    kind(
        "group",
        "group",
        Icon::Group,
        'g',
        "its own targets and platforms",
    ),
    kind(
        "target",
        "target",
        Icon::Target,
        't',
        "server, client, mrpack, packwiz…",
    ),
    kind(
        "platform",
        "platform",
        Icon::Platform,
        'p',
        "NeoForge, Fabric, Paper…",
    ),
    kind("include", "include", Icon::Include, 'i', "another modpack"),
];

pub struct AddMenu {
    pub container: EntryId,
    pub place: InsertionPoint,
    pub choices: Vec<MenuChoice>,
    pub selected: usize,
}

fn unused_name(wanted: &str, is_taken: impl Fn(&str) -> bool) -> String {
    if is_taken(wanted) {
        (2..=u32::MAX)
            .map(|number| format!("{wanted}-{number}"))
            .find(|name| !is_taken(name))
            .unwrap_or_default()
    } else {
        wanted.to_owned()
    }
}

pub(crate) fn build_path(name: &str) -> String {
    format!("{BUILD_FOLDER}/{name}")
}

fn folders_in_use(entries: &[Entry], found: &mut Vec<String>) {
    for entry in Entry::walk(entries) {
        if entry.is_a_directory() {
            let folder = entry.inner_folder();
            if !folder.is_empty() && !found.contains(&folder) {
                found.push(folder);
            }
        }
    }
}

struct NewNode {
    written: Vec<(String, KdlValue)>,
    to_type: Option<NameToType>,
}

impl NameToType {
    fn suggesting(field: String, already_typed: &str, when_empty: Option<String>) -> Self {
        Self {
            field,
            already_typed: already_typed.to_owned(),
            when_empty,
            folders: Vec::new(),
        }
    }
}

fn text(name: &str, value: impl Into<String>) -> (String, KdlValue) {
    (name.to_owned(), KdlValue::String(value.into()))
}

fn variants_of(node: &str) -> Option<(String, Vec<AllowedValue>)> {
    if ![ADDON, "platform", "include", "target"].contains(&node) {
        return None;
    }

    blank_fields(node)
        .into_iter()
        .find_map(|field| match field.kind {
            FieldKind::Choice(choices) => Some((field.name, choices)),
            _ => None,
        })
}

fn logo_of_variant(node: &str, variant: &str) -> Option<Icon> {
    match node {
        ADDON => source_named(variant).map(|source| addon_icon(source.addon_kind(), "", false)),
        "platform" => Icon::of_platform_named(variant),
        _ => Icon::of_format_named(variant),
    }
}

fn type_name_of(source: SourceKind) -> &'static str {
    source.addon_kind().type_name()
}

fn source_named(type_name: &str) -> Option<SourceKind> {
    SourceKind::ALL
        .into_iter()
        .find(|source| type_name_of(*source) == type_name)
}

pub(crate) fn format_logo(entry: &Entry, field: &EntryField, choice: &str) -> Option<Icon> {
    if !matches!(entry.item, Item::Line(Line::Target(_) | Line::Include(_))) {
        return None;
    }
    let (deciding, _) = variants_of(entry.node_name())?;

    (field.name == deciding)
        .then(|| logo_of_variant(entry.node_name(), choice))
        .flatten()
}

impl App {
    fn place_of_a_new_node(&self) -> (&Entry, InsertionPoint) {
        let anchor = self.tree.anchor_for_placing(&self.pack);
        let (container, place) = match anchor {
            None => (&self.pack.top, InsertionPoint::End),
            Some(entry)
                if entry.holds_entries() && !matches!(entry.item, Item::Line(Line::Include(_))) =>
            {
                (entry, InsertionPoint::Into(entry.id.clone()))
            }
            Some(entry) => {
                let above = Entry::lineage(&self.pack.entries, &entry.id).unwrap_or_default();
                let parent = above.iter().rev().nth(1).copied().unwrap_or(&self.pack.top);

                (parent, InsertionPoint::After(entry.id.clone()))
            }
        };

        (container, place)
    }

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

    pub(crate) fn on_add_menu_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l' | ' ') => self.add_chosen(),
            code => {
                let Some(menu) = self.add_menu() else {
                    return;
                };
                let lettered = menu
                    .choices
                    .iter()
                    .position(|choice| choice.letter.map(KeyCode::Char) == Some(code));
                match lettered {
                    Some(index) => {
                        self.select(index);
                        self.add_chosen();
                    }
                    None => self.move_by_key(code),
                }
            }
        }
    }

    pub(crate) fn add_chosen(&mut self) {
        let Some(menu) = self.add_menu() else {
            return;
        };
        let Some(choice) = menu.choices.get(menu.selected).copied() else {
            return;
        };
        let (container, place) = (menu.container.clone(), menu.place.clone());
        let chosen_source = choice.variant.filter(|_| choice.node == ADDON);
        if let Some(source) = chosen_source.and_then(source_named) {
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
                    let name = type_name_of(source);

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
                node,
                variant: Some(variant.name),
                icon: kind.icon,
                logo: logo_of_variant(node, variant.name),
                label: variant.name,
                words: "",
                letter: None,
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

    // A target may declare each platform once, however many groups it is under.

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
            ADDON => type_name_of(self.ui.settings.add_from),
            "target" if serves_plugins || has_a_client => "server",
            "target" => "client",
            "platform" if header.minecraft().is_none() => PlatformKind::Minecraft.type_name(),
            "platform" if header.platform_names().is_empty() => PlatformKind::NeoForge.type_name(),
            "platform" => PlatformKind::Fabric.type_name(),
            _ => "packwiz",
        }
    }

    fn add_node(&mut self, choice: MenuChoice, container: &Entry, place: InsertionPoint) {
        let Some(NewNode { written, to_type }) = AddMenu::node_for(&self.pack, &choice, container)
        else {
            return;
        };
        let node = choice.node;
        if !self.tree.filter.value().is_empty() {
            self.clear_filter();
        }
        let undo_to = self.pack.history.len();
        let added = self.edit(&Edit::AddNode {
            place,
            node: node.to_owned(),
            fields: written,
        });
        let Some(id) = added else {
            return;
        };
        self.reveal(&id);
        let first_missing = || {
            let fields = self.pack.document.fields(&id);
            let missing = fields
                .into_iter()
                .find(|field| field.required && field.value.is_none())?;

            Some(NameToType::suggesting(missing.name, "", None))
        };
        if let Some(wanted) = to_type.or_else(first_missing) {
            self.ask_for_the_name(node, id, undo_to, wanted);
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

    fn folders_to_suggest(pack: &KnownPack, container: &Entry) -> Vec<Folder> {
        if !matches!(container.item, Item::Pack | Item::Line(Line::Group(_))) {
            return Vec::new();
        }
        let header = pack.header_of(Some(container));
        let known: &[(&str, &str)] = match ProjectKind::in_folder("", &header.loaders) {
            ProjectKind::Plugin => &PLUGIN_SERVER_FOLDERS,
            _ => &MOD_PACK_FOLDERS,
        };
        let mut used = Vec::new();
        folders_in_use(&pack.entries, &mut used);
        used.retain(|folder| known.iter().all(|(path, _)| path != folder));

        let known = known.iter().map(|(path, words)| Folder {
            path: (*path).to_owned(),
            words,
        });
        let used = used.into_iter().map(|path| Folder { path, words: "" });

        known.chain(used).collect()
    }

    fn node_for(pack: &KnownPack, choice: &MenuChoice, container: &Entry) -> Option<NewNode> {
        let node = choice.node;
        let first = blank_fields(node).first()?.name.clone();
        let (written, to_type) = match (node, choice.variant) {
            ("dir", _) => {
                let to_type = NameToType {
                    folders: Self::folders_to_suggest(pack, container),
                    ..NameToType::suggesting(first.clone(), "", None)
                };

                (vec![text(&first, NAMELESS_FOLDER)], Some(to_type))
            }
            ("group", _) => {
                let taken = |name: &str| {
                    Entry::walk(&pack.entries).any(|entry| entry.is_a_group() && entry.name == name)
                };
                let name = unused_name("group", taken);
                let to_type = NameToType::suggesting(first.clone(), "", Some(name.clone()));

                (vec![text(&first, name)], Some(to_type))
            }
            ("target", Some(variant)) => {
                let taken =
                    |name: &str| pack.header.targets.iter().any(|target| target.name == name);
                let name = unused_name(variant, taken);
                let to_type = NameToType::suggesting(first.clone(), &name, Some(name.clone()));
                let written = vec![
                    text(&first, name.clone()),
                    text("path", build_path(&name)),
                    text("type", variant),
                ];

                (written, Some(to_type))
            }
            (_, Some(variant)) => {
                let (field, _) = variants_of(node)?;

                (vec![text(&field, variant)], None)
            }
            _ => return None,
        };

        Some(NewNode { written, to_type })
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
