use kdl::KdlValue;
use mcman_edit::{
    kdl::blank_fields, AllowedValue, Edit, Entry, EntryField, FieldKind, InsertionPoint, Item,
};
use mcman_model::{addons::AddonKind, manifest::Line, project_kind::ProjectKind};

use crate::{
    app::{add_menu::MenuChoice, pack::KnownPack, App, Folder, NameToType},
    icons::Icon,
    view::addon_icon,
};

pub(super) const ADDON: &str = "use";
const BUILD_FOLDER: &str = "./build";
const NAMELESS_FOLDER: &str = "folder";

const MOD_PACK_FOLDERS: [Folder; 8] = [
    Folder::new("mods", "mod jars"),
    Folder::new("config", "mod settings"),
    Folder::new("resourcepacks", "textures"),
    Folder::new("shaderpacks", "shaders"),
    Folder::new("datapacks", ""),
    Folder::new("defaultconfigs", "starting settings"),
    Folder::new("kubejs", "scripts"),
    Folder::new("kubejs/config", ""),
];

const PLUGIN_SERVER_FOLDERS: [Folder; 3] = [
    Folder::new("plugins", "plugin jars"),
    Folder::new("config", "server settings"),
    Folder::new("world/datapacks", ""),
];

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

fn folders_in_use(entries: &[Entry]) -> Vec<String> {
    let mut found = Vec::new();
    let mut waiting: Vec<&Entry> = entries.iter().rev().collect();
    while let Some(entry) = waiting.pop() {
        if matches!(entry.item, Item::Line(Line::Package(_))) {
            continue;
        }
        waiting.extend(entry.children.iter().rev());
        if !entry.is_a_directory() {
            continue;
        }
        let folder = entry.inner_folder();
        if !folder.is_empty() && !found.contains(&folder) {
            found.push(folder);
        }
    }

    found
}

struct NewNode {
    written: Vec<(String, KdlValue)>,
    to_type: Option<NameToType>,
}

fn text(name: &str, value: impl Into<String>) -> (String, KdlValue) {
    (name.to_owned(), KdlValue::String(value.into()))
}

pub(super) fn variants_of(node: &str) -> Option<(String, Vec<AllowedValue>)> {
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

pub(super) fn logo_of_variant(node: &str, variant: &str) -> Option<Icon> {
    match node {
        ADDON | "include" => AddonKind::ALL
            .iter()
            .find(|source| source.type_name() == variant)
            .map(|source| addon_icon(*source, "", false)),
        "platform" => Icon::of_platform_named(variant),
        _ => Icon::of_format_named(variant),
    }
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
    pub(super) fn place_of_a_new_node(&self) -> (&Entry, InsertionPoint) {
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

    pub(super) fn add_node(
        &mut self,
        choice: MenuChoice,
        container: &Entry,
        place: InsertionPoint,
    ) {
        let Some(NewNode { written, to_type }) = NewNode::of(&self.pack, &choice, container) else {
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

            Some(NameToType::new(missing.name, "", None))
        };
        if let Some(wanted) = to_type.or_else(first_missing) {
            self.ask_for_the_name(node, id, undo_to, wanted);
        }
    }
}

impl NewNode {
    fn folders_to_suggest(pack: &KnownPack, container: &Entry) -> Vec<Folder> {
        if !matches!(container.item, Item::Pack | Item::Line(Line::Group(_))) {
            return Vec::new();
        }
        let header = pack.header_of(Some(container));
        let known: &[Folder] = match ProjectKind::in_folder("", &header.loaders) {
            ProjectKind::Plugin => &PLUGIN_SERVER_FOLDERS,
            ProjectKind::Mod
            | ProjectKind::ResourcePack
            | ProjectKind::Shader
            | ProjectKind::DataPack => &MOD_PACK_FOLDERS,
        };
        let used = folders_in_use(&pack.entries)
            .into_iter()
            .filter(|path| known.iter().all(|folder| folder.path != *path))
            .map(|path| Folder {
                path: path.into(),
                words: "",
            });

        known.iter().cloned().chain(used).collect()
    }

    fn of(pack: &KnownPack, choice: &MenuChoice, container: &Entry) -> Option<Self> {
        let node = choice.node;
        let first = blank_fields(node).first()?.name.clone();
        let (written, to_type) = match (node, choice.variant) {
            ("dir", _) => {
                let to_type = NameToType {
                    folders: Self::folders_to_suggest(pack, container),
                    ..NameToType::new(first.clone(), "", None)
                };

                (vec![text(&first, NAMELESS_FOLDER)], Some(to_type))
            }
            ("group", _) => {
                let taken = |name: &str| {
                    Entry::walk(&pack.entries).any(|entry| entry.is_a_group() && entry.name == name)
                };
                let name = unused_name("group", taken);
                let to_type = NameToType::new(first.clone(), "", Some(name.clone()));

                (vec![text(&first, name)], Some(to_type))
            }
            ("target", Some(variant)) => {
                let taken =
                    |name: &str| pack.header.targets.iter().any(|target| target.name == name);
                let name = unused_name(variant, taken);
                let to_type = NameToType::new(first.clone(), &name, Some(name.clone()));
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

        Some(Self { written, to_type })
    }
}
