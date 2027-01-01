use std::collections::HashSet;

use mcman_edit::{AllowedValue, Entry, InsertionPoint, Item};
use mcman_model::{
    manifest::{Line, TargetType},
    platform::PlatformKind,
    project_kind::ProjectKind,
};

use super::AddMenu;
use crate::{
    app::{
        new_node::{logo_of_variant, ADDON},
        pack::KnownPack,
        App,
    },
    icons::Icon,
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

pub(super) const ADDON_CHOICE: MenuChoice = MenuChoice::of_node(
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

impl AddMenu {
    pub(super) fn of_nodes(pack: &KnownPack, container: &Entry, place: InsertionPoint) -> Self {
        let takes = pack.document.takes(container);
        let choices = KINDS
            .iter()
            .filter(|kind| takes.contains(&kind.node))
            .copied()
            .collect();

        Self {
            container: container.id.clone(),
            place,
            choices,
            selected: 0,
        }
    }

    pub(super) fn of_variants(
        app: &App,
        kind: MenuChoice,
        variants: &[AllowedValue],
        container: &Entry,
        place: InsertionPoint,
    ) -> Self {
        let node = kind.node;
        let declared = match node {
            "platform" => Self::platforms_above_and_below(&app.pack, container),
            _ => HashSet::new(),
        };
        let offered: Vec<&AllowedValue> = match node {
            ADDON | "include" => app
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
        let usual = Self::usual_variant(app, node, container);
        let selected = choices
            .iter()
            .position(|choice| choice.variant == Some(usual))
            .unwrap_or_default();

        Self {
            container: container.id.clone(),
            place,
            choices,
            selected,
        }
    }

    fn usual_variant(app: &App, node: &str, container: &Entry) -> &'static str {
        let header = app.pack.header_of(Some(container));
        let serves_plugins = ProjectKind::in_folder("", &header.loaders) == ProjectKind::Plugin;
        let has_a_client = app
            .pack
            .header
            .targets
            .iter()
            .any(|one| one.kind == TargetType::Client);

        match node {
            "target" if serves_plugins || has_a_client => "server",
            "target" => "client",
            "platform" if header.minecraft().is_none() => PlatformKind::Minecraft.type_name(),
            "platform" if header.platform_names().is_empty() => PlatformKind::NeoForge.type_name(),
            "platform" => PlatformKind::Fabric.type_name(),
            _ => app.ui.settings.add_from.type_name(),
        }
    }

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
