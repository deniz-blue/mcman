use mcman_edit::{
    introduced_problems, kdl::blank_fields, Edit, Entry, EntryId, EntryKind, Field, FieldKind,
    FieldValue, PackDocument, Place,
};
use mcman_model::platform::PlatformKind;
use mcman_ops::editing::{PlatformVersion, ProjectKind};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use crate::{
    app::{confirm::lineage, keys::moved, App, EntryPage, Page, PageRow, VersionsWanted},
    icons::Icon,
    worker::Command,
};

const ADDON: &str = "use";
const BUILD_FOLDER: &str = "./build";

#[derive(Clone, Copy)]
pub struct NewKind {
    pub node: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub letter: char,
    pub words: &'static str,
}

const fn kind(
    node: &'static str,
    label: &'static str,
    icon: Icon,
    letter: char,
    words: &'static str,
) -> NewKind {
    NewKind {
        node,
        label,
        icon,
        letter,
        words,
    }
}

const KINDS: [NewKind; 6] = [
    kind(
        ADDON,
        "addon",
        Icon::Box,
        'a',
        "mod, plugin, resource pack, config…",
    ),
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
    pub place: Place,
    pub kinds: Vec<NewKind>,
    pub selected: usize,
}

pub struct Draft {
    pub kind: NewKind,
    undo_to: usize,
    version_wanted: Option<VersionsWanted>,
}

fn free(candidates: &[&str], is_taken: impl Fn(&str) -> bool) -> String {
    let unused = candidates.iter().find(|name| !is_taken(name));

    unused.map_or_else(
        || {
            (2..)
                .map(|number| format!("{}-{number}", candidates[0]))
                .find(|name| !is_taken(name))
                .unwrap_or_default()
        },
        |name| (*name).to_owned(),
    )
}

fn build_path(name: &str) -> String {
    format!("{BUILD_FOLDER}/{name}")
}

fn any_named(entries: &[Entry], kind: EntryKind, name: &str) -> bool {
    entries.iter().any(|entry| {
        entry.kind == kind && entry.name == name || any_named(&entry.children, kind, name)
    })
}

fn text(name: &str, value: impl Into<String>) -> (String, FieldValue) {
    (name.to_owned(), FieldValue::Text(value.into()))
}

fn unset_version(entry: &Entry) -> Option<(String, PlatformKind)> {
    entry.fields.iter().find_map(|field| match field.kind {
        FieldKind::PlatformVersion(platform) if field.value.is_none() => {
            Some((field.name.clone(), platform))
        }
        _ => None,
    })
}

fn best_of(versions: &[PlatformVersion]) -> Option<&PlatformVersion> {
    let stable = versions.iter().find(|version| version.note == "stable");
    let released = || versions.iter().find(|version| version.note != "beta");

    stable.or_else(released).or_else(|| versions.first())
}

impl App {
    pub(crate) fn add_at_cursor(&mut self) {
        let anchor = self.anchor();
        let (container, place) = match anchor {
            None => (&self.top, Place::End),
            Some(entry) if entry.holds_entries() => (entry, Place::Into(entry.id.clone())),
            Some(entry) => {
                let above = lineage(&self.entries, &entry.id).unwrap_or_default();
                let parent = above.iter().rev().nth(1).copied().unwrap_or(&self.top);

                (parent, Place::After(entry.id.clone()))
            }
        };
        let kinds: Vec<NewKind> = KINDS
            .iter()
            .filter(|kind| container.takes.contains(&kind.node))
            .copied()
            .collect();

        if kinds.iter().all(|kind| kind.node == ADDON) {
            return self.start_adding();
        }
        let container = container.id.clone();
        self.open_page(Page::AddMenu(AddMenu {
            container,
            place,
            kinds,
            selected: 0,
        }));
    }

    pub(crate) fn add_menu(&self) -> Option<&AddMenu> {
        match self.page() {
            Page::AddMenu(menu) => Some(menu),
            _ => None,
        }
    }

    pub(crate) fn on_add_menu_key(&mut self, key: KeyEvent) {
        let page_rows = self.page_rows;
        match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l' | ' ') => self.add_chosen(),
            code => {
                if let Some(Page::AddMenu(menu)) = self.page_mut() {
                    let lettered = menu
                        .kinds
                        .iter()
                        .position(|kind| code == KeyCode::Char(kind.letter));
                    match lettered {
                        Some(index) => {
                            menu.selected = index;
                            self.add_chosen();
                        }
                        None => {
                            menu.selected = moved(menu.selected, code, menu.kinds.len(), page_rows);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn add_chosen(&mut self) {
        let Some(menu) = self.add_menu() else {
            return;
        };
        let Some(kind) = menu.kinds.get(menu.selected).copied() else {
            return;
        };
        let (container, place) = (menu.container.clone(), menu.place.clone());
        self.back();

        match kind.node {
            ADDON => self.start_adding(),
            _ => self.start_draft(kind, &container, place),
        }
    }

    fn start_draft(&mut self, kind: NewKind, container: &EntryId, place: Place) {
        let Some(container) = self.entry_by_id(container) else {
            return;
        };
        let undo_to = self.history.len();
        let fields = self.guesses(kind.node, &container);
        let added = self.edit(Edit::AddNode {
            place,
            node: kind.node.to_owned(),
            fields,
        });
        let Some(id) = added else {
            return;
        };
        self.open_page(Page::Entry(EntryPage {
            id,
            selected: 0,
            typing: None,
            draft: Some(Draft {
                kind,
                undo_to,
                version_wanted: None,
            }),
        }));
        self.select_what_is_missing();
        self.guess_version();
    }

    fn select_what_is_missing(&mut self) {
        let rows = self.selectable_page_rows();
        let is_missing = |row: &PageRow| {
            matches!(
                row,
                PageRow::Field(Field {
                    required: true,
                    value: None,
                    ..
                })
            )
        };
        let missing = rows.iter().position(is_missing);
        let add = || rows.iter().position(|row| *row == PageRow::Add);
        let selected = missing.or_else(add).unwrap_or_default();

        if let Some(page) = self.entry_page_mut() {
            page.selected = selected;
        }
    }

    fn guesses(&self, node: &str, container: &Entry) -> Vec<(String, FieldValue)> {
        let fields = blank_fields(node);
        let Some(first) = fields.first() else {
            return Vec::new();
        };
        let header = self.header_of(Some(container));
        let kind_here = ProjectKind::in_folder("", &header.loaders);

        match node {
            "dir" => {
                let taken = |name: &str| {
                    container
                        .children
                        .iter()
                        .any(|entry| entry.kind == EntryKind::Directory && entry.name == name)
                };
                let folder = free(&[kind_here.folder(), "config", "files"], taken);

                vec![text(&first.name, folder)]
            }
            "group" => {
                let taken = |name: &str| any_named(&self.entries, EntryKind::Group, name);

                vec![text(&first.name, free(&["group"], taken))]
            }
            "target" => {
                let taken =
                    |name: &str| self.header.targets.iter().any(|target| target.name == name);
                let sides: &[&str] = match kind_here {
                    ProjectKind::Plugin => &["server"],
                    _ => &["client", "server"],
                };
                let name = free(sides, taken);
                let side = name.split('-').next().unwrap_or_default();

                vec![
                    text(&first.name, name.clone()),
                    text("path", build_path(&name)),
                    text("type", side),
                ]
            }
            "platform" => {
                let platform = match (&header.minecraft, header.platform_names().is_empty()) {
                    (None, _) => PlatformKind::Minecraft,
                    (Some(_), true) => PlatformKind::NeoForge,
                    (Some(_), false) => PlatformKind::Fabric,
                };

                vec![text(&first.name, platform.type_name())]
            }
            "include" => vec![text(&first.name, "packwiz")],
            _ => Vec::new(),
        }
    }

    pub(crate) fn document_without_draft(&self) -> &dyn PackDocument {
        let before = self.pages.iter().find_map(|page| match page {
            Page::Entry(page) => self.history.get(page.draft.as_ref()?.undo_to),
            _ => None,
        });

        before.map_or(self.document.as_ref(), |(before, _)| before.as_ref())
    }

    pub(crate) fn draft(&self) -> Option<&Draft> {
        self.entry_page()?.draft.as_ref()
    }

    pub(crate) fn guess_version(&mut self) {
        let Some(entry) = self.draft().and_then(|_| self.entry_on_page()) else {
            return;
        };
        let Some((_, platform)) = unset_version(&entry) else {
            return;
        };
        let wanted = VersionsWanted {
            platform,
            minecraft: self.header_of(Some(&entry)).minecraft.clone(),
        };
        self.commands
            .push(Command::PlatformVersions(wanted.clone()));
        if let Some(draft) = self.entry_page_mut().and_then(|page| page.draft.as_mut()) {
            draft.version_wanted = Some(wanted);
        }
    }

    pub(crate) fn guessed_version_arrived(
        &mut self,
        wanted: &VersionsWanted,
        found: &[PlatformVersion],
    ) {
        let waiting = self.pages.iter_mut().find_map(|page| match page {
            Page::Entry(page) => {
                let draft = page.draft.as_mut()?;
                draft.version_wanted.take_if(|asked| asked == wanted)?;

                Some(page.id.clone())
            }
            _ => None,
        });
        let Some(id) = waiting else {
            return;
        };
        let unset = self
            .entry_by_id(&id)
            .and_then(|entry| unset_version(&entry));

        if let (Some((name, _)), Some(best)) = (unset, best_of(found)) {
            let value = Some(FieldValue::Text(best.version.clone()));
            if self
                .document
                .apply(&Edit::SetField { id, name, value })
                .is_ok()
            {
                self.reread();
            }
        }
    }

    pub(crate) fn follow_draft_change(&mut self, before: &Entry, changed: &str) {
        let is_of_the_draft =
            self.draft().is_some() && self.entry_page().is_some_and(|page| page.id == before.id);
        let is_first = before
            .fields
            .first()
            .is_some_and(|field| field.name == changed);
        if !is_of_the_draft || !is_first {
            return;
        }
        let written = |entry: &Entry, name: &str| entry.field(name)?.value.clone();
        let was_built_from_name = written(before, "path")
            .zip(written(before, changed))
            .is_some_and(|(path, name)| path == build_path(&name));
        let name = self
            .entry_on_page()
            .and_then(|entry| written(&entry, changed));

        match name {
            Some(name) if was_built_from_name => {
                let path = text("path", build_path(&name));
                self.edit(Edit::SetField {
                    id: before.id.clone(),
                    name: path.0,
                    value: Some(path.1),
                });
            }
            _ => self.guess_version(),
        }
    }

    pub(crate) fn keep_draft(&mut self) {
        let Some(page) = self.entry_page() else {
            return;
        };
        let (id, Some(undo_to)) = (page.id.clone(), page.draft.as_ref().map(|d| d.undo_to)) else {
            return;
        };
        let Some((before, _)) = self.history.get(undo_to) else {
            return;
        };
        let mistakes = introduced_problems(before.problems(), self.document.problems());
        if let Some(mistake) = mistakes.first() {
            return self.complain(mistake);
        }
        self.history.truncate(undo_to + 1);
        if let Some(page) = self.entry_page_mut() {
            page.draft = None;
        }
        self.back();
        self.reveal(&id);
    }

    pub(crate) fn drop_if_draft(&mut self, closed: Page) {
        let Page::Entry(EntryPage {
            draft: Some(draft), ..
        }) = closed
        else {
            return;
        };
        if self.history.len() <= draft.undo_to {
            return;
        }
        self.history.truncate(draft.undo_to + 1);
        if let Some((document, cursor)) = self.history.pop() {
            self.document = document;
            self.cursor = cursor;
            self.reread();
        }
    }
}
