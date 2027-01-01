use std::collections::HashMap;

use mcman_edit::{entry_name, Edit, EditError, Entry, EntryId, InsertionPoint, Item, NewAddon};
use mcman_editing::{additions::PlannedAddons, find::SearchResult, source_kind::SourceKind};
use mcman_model::addons::{AddonKind, AddonSource};
use mcman_model::manifest::Line;
use mcman_model::project_kind::ProjectKind;
use mcman_types::Side;

use crate::{
    app::{
        changes::{entry_at_name_path, name_paths},
        pack::KnownPack,
        pages::{AddChoices, FolderFor},
        tree::TreePage,
        ui::{Notice, QuickAdd, Ui},
        AddPage, App, ConfirmPage, DestinationPage, Page, SideSetting,
    },
    icons::Icon,
    worker::WorkerRequest,
};

impl App {
    pub(crate) fn ask_to_add(&mut self, found: SearchResult, addon: AddonSource) {
        let selected = if self.pack.document.side_choices().is_empty() {
            1
        } else {
            2
        };
        let add_choices = self.add_choices();
        let asked = self.ask_for_a_plan(&found.title, addon.clone(), &add_choices);
        self.open_page(Page::Confirm(Box::new(ConfirmPage {
            found,
            addon,
            add_choices,
            plan: asked.refused.map(Err),
            generation: asked.generation,
            side: None,
            selected,
            adds_when_planned: false,
        })));
    }

    pub(crate) fn add_choices(&self) -> AddChoices {
        let beside = self
            .tree
            .anchor_for_placing(&self.pack)
            .and_then(|anchor| self.pack.name_path(&anchor.id));
        let add = self.add_page();

        AddChoices {
            kind: add.map_or(ProjectKind::Mod, |add| add.kind),
            source: add.map_or(SourceKind::Modrinth, AddPage::source),
            destination: add.and_then(|add| add.destination.clone()),
            beside,
        }
    }

    fn plan_again(&mut self) {
        let destination = self.add_page().and_then(|add| add.destination.clone());
        let Some(Page::Confirm(confirm)) = self.pages.last_mut() else {
            return;
        };
        confirm.add_choices.destination = destination;
        let (title, addon) = (confirm.found.title.clone(), confirm.addon.clone());
        let add_choices = confirm.add_choices.clone();
        let asked = self.ask_for_a_plan(&title, addon, &add_choices);

        if let Some(Page::Confirm(confirm)) = self.pages.last_mut() {
            confirm.generation = asked.generation;
            confirm.plan = asked.refused.map(Err);
        }
    }

    fn ask_for_a_plan(
        &mut self,
        title: &str,
        addon: AddonSource,
        add_choices: &AddChoices,
    ) -> AskedPlan {
        let generation = self.ui.next_generation();
        let refused = self.send_plan(generation, title, addon, add_choices).err();

        AskedPlan {
            generation,
            refused,
        }
    }

    fn send_plan(
        &mut self,
        generation: u64,
        title: &str,
        addon: AddonSource,
        add_choices: &AddChoices,
    ) -> Result<InsertionPoint, String> {
        if self.add_page().is_none() {
            return Err("nothing is being added".to_owned());
        }
        let source = addon.kind();
        if source != AddonKind::Modrinth && holds(&self.pack.entries, source, &entry_name(&addon)) {
            return Err(format!("{title} is already there"));
        }
        let kind = add_choices.kind;
        let folder = kind.install_folder(source);
        let place = add_choices.place(&self.pack, folder, source);
        self.ui.worker_requests.push(WorkerRequest::Plan {
            generation,
            document: self.pack.document.duplicate(),
            addon: Box::new(addon),
            place: place.clone(),
            kind,
        });

        Ok(place)
    }

    pub(crate) fn add_straight_away(&mut self, title: &str, addon: AddonSource) {
        if self.ui.busy.is_some() {
            return;
        }
        let generation = self.ui.next_generation();
        let add_choices = self.add_choices();

        match self.send_plan(generation, title, addon.clone(), &add_choices) {
            Ok(place) => {
                self.ui.quick_add = Some(QuickAdd {
                    generation,
                    place,
                    addon,
                });
                self.ui.busy = Some("adding");
            }
            Err(problem) => self.ui.complain(problem),
        }
    }

    pub(crate) fn planned(&mut self, generation: u64, planned: Result<PlannedAddons, String>) {
        if let Some(quick) = self
            .ui
            .quick_add
            .take_if(|quick| quick.generation == generation)
        {
            self.ui.busy = None;
            match planned {
                Ok(planned) => self.add(planned, quick.place, None, quick.addon),
                Err(error) => self.ui.complain(error),
            }
            return;
        }
        let shown = self.pages.len().saturating_sub(1);
        let waiting = self
            .pages
            .iter_mut()
            .enumerate()
            .find_map(|(depth, page)| match page {
                Page::Confirm(confirm) if confirm.generation == generation => {
                    Some((depth, confirm))
                }
                _ => None,
            });
        let Some((depth, confirm)) = waiting else {
            return;
        };
        let request = confirm.take_plan(planned);
        if depth == shown {
            self.carry_out(request);
        }
    }

    pub(crate) fn add_confirmed(
        &mut self,
        planned: PlannedAddons,
        side: Option<SideSetting>,
        addon: AddonSource,
        add_choices: &AddChoices,
    ) {
        if self.add_page().is_none() {
            return;
        }
        let folder = add_choices.kind.install_folder(addon.kind());
        let place = add_choices.place(&self.pack, folder, addon.kind());
        self.back();
        self.add(planned, place, side, addon);
    }

    pub(crate) fn destination_shown(&self) -> Option<EntryId> {
        self.add_page()?.folder_shown(&self.pack, &self.tree)
    }

    pub(crate) fn choose_destination(&mut self) {
        let is_shown = matches!(self.page(), Some(Page::Destination(_)));
        if self.add_page().is_none() || self.pack.is_browsing() || is_shown {
            return;
        }
        let add_choices = match self.page() {
            Some(Page::Confirm(confirm)) => confirm.add_choices.clone(),
            _ => self.add_choices(),
        };
        let shown = add_choices.folder_shown(&self.pack);
        let selected = self
            .pack
            .destinations(None)
            .iter()
            .position(|lineage| lineage.last().map(|entry| entry.id.clone()) == shown)
            .unwrap_or_default();

        self.open_page(Page::Destination(Box::new(DestinationPage {
            selected,
            picking: FolderFor::Addition(add_choices),
        })));
    }

    pub(crate) fn choose_new_folder(&mut self, entry: &Entry) {
        if !self.pack.can_be_moved_elsewhere(entry) {
            return;
        }
        let held_by = self.pack.folder_holding(&entry.id);
        let selected = self
            .pack
            .destinations(Some(&entry.id))
            .iter()
            .position(|lineage| lineage.last().map(|folder| folder.id.clone()) == held_by)
            .unwrap_or_default();

        self.open_page(Page::Destination(Box::new(DestinationPage {
            selected,
            picking: FolderFor::Moved(entry.id.clone()),
        })));
    }

    fn move_to_folder(&mut self, id: EntryId, folder: Option<EntryId>) {
        if folder == self.pack.folder_holding(&id) {
            return;
        }
        let place = folder.map_or(InsertionPoint::End, InsertionPoint::Into);
        if let Some(moved) = self.edit(&Edit::Move { id, place }) {
            self.reveal(&moved);
            if let Some(page) = self.entry_page_mut() {
                page.id = moved;
            }
        }
    }

    pub(crate) fn set_destination(&mut self, moving: Option<EntryId>, folder: Option<EntryId>) {
        if let Some(id) = moving {
            self.back();

            return self.move_to_folder(id, folder);
        }
        let folder = folder.and_then(|id| Entry::find(&self.pack.entries, &id));
        let header = self.pack.header_of(folder);
        let (path, inner_folder) = match folder {
            Some(entry) => {
                let mut paths = Vec::new();
                name_paths(&self.pack.entries, &[], Entry::holds_entries, &mut paths);
                let path = paths.into_iter().find(|(id, _)| *id == entry.id);

                (path.map(|(_, path)| path), entry.inner_folder())
            }
            None => (Some(Vec::new()), String::new()),
        };
        self.back();
        let holds_only_downloads = self.pack.document.manifest().is_none();
        let is_searching = matches!(self.page(), Some(Page::Add(_)));
        if let Some(add) = self.add_page_mut() {
            add.destination = path;
            if is_searching {
                add.kind = ProjectKind::in_folder(&inner_folder, &header.loaders);
                add.offer(SourceKind::offered(&header, holds_only_downloads));
            }
        }
        if is_searching {
            self.search_again();
        } else {
            self.plan_again();
        }
    }

    pub(crate) fn add(
        &mut self,
        planned: PlannedAddons,
        chosen_place: InsertionPoint,
        side: Option<SideSetting>,
        source: AddonSource,
    ) {
        let unavailable: Vec<String> = planned
            .iter()
            .filter_map(|item| item.as_ref().err().cloned())
            .collect();
        let mut addons: Vec<NewAddon> = planned.into_iter().flatten().collect();
        if let (Some(SideSetting(side)), Some(primary)) = (side, addons.first_mut()) {
            primary.side = side;
        }
        let before = self.pack.document.duplicate();
        let mut places: HashMap<&str, InsertionPoint> = HashMap::new();
        if let Some(primary) = addons.first() {
            places.insert(primary.folder, chosen_place);
        }
        let mut added: Vec<NewAddon> = Vec::new();
        let mut first = None;
        let mut problems = Vec::new();

        for addon in addons {
            let place = places
                .get(addon.folder)
                .cloned()
                .unwrap_or(InsertionPoint::End);
            let edit = Edit::Add {
                place,
                addon: Box::new(addon.clone()),
            };

            match self.pack.document.apply(&edit) {
                Ok(id) => {
                    if let Some(id) = id {
                        first.get_or_insert_with(|| id.clone());
                        places.insert(addon.folder, InsertionPoint::After(id));
                    }
                    added.push(addon);
                }
                Err(EditError::AlreadyExists(path)) => {
                    problems.push(format!("{path} is there for another side"));
                }
                Err(error) => problems.push(error.to_string()),
            }
        }
        if !added.is_empty() {
            self.remember(before);
            self.pack.added.push(source);
        }
        self.reread();
        if let Some(id) = first {
            self.reveal(&id);
        }
        self.ui.report(&added, &unavailable, problems);
    }
}

impl TreePage {
    pub(crate) fn anchor<'a>(&self, pack: &'a KnownPack) -> Option<&'a Entry> {
        let rows = self.rows(pack);
        let mut index = self.cursor;

        loop {
            let row = rows.get(index)?;
            if pack.is_the_pack(&row.entry.id) {
                return None;
            }
            if !row.entry.is_on_disk() {
                return Some(row.entry);
            }
            let parent = row.parent?;
            index = rows.iter().position(|row| row.entry.id == *parent)?;
        }
    }

    pub(crate) fn anchor_for_placing<'a>(&self, pack: &'a KnownPack) -> Option<&'a Entry> {
        let anchor = self.anchor(pack)?;

        Entry::lineage(&pack.entries, &anchor.id)?
            .into_iter()
            .find(|entry| matches!(entry.item, Item::Line(Line::Include(_))))
            .or(Some(anchor))
    }
}

impl KnownPack {
    pub(crate) fn place_for(
        &self,
        anchor: Option<&Entry>,
        folder: &str,
        source: AddonKind,
    ) -> InsertionPoint {
        match source {
            AddonKind::PaperMc | AddonKind::Fabric | AddonKind::NeoForge | AddonKind::Forge => {
                InsertionPoint::End
            }
            AddonKind::File | AddonKind::Folder => place_beside(anchor),
            AddonKind::Modrinth
            | AddonKind::CurseForge
            | AddonKind::Hangar
            | AddonKind::Spigot
            | AddonKind::GitHub
            | AddonKind::Maven
            | AddonKind::Jenkins
            | AddonKind::BuildTools
            | AddonKind::Git
            | AddonKind::Download => self.place_in(anchor, folder),
        }
    }

    fn place_in(&self, current: Option<&Entry>, folder: &str) -> InsertionPoint {
        let lineage = current
            .and_then(|entry| Entry::lineage(&self.entries, &entry.id))
            .unwrap_or_default();
        let inside = current.map(Entry::inner_folder).unwrap_or_default();
        let in_package = lineage
            .iter()
            .rev()
            .skip(1)
            .any(|entry| matches!(entry.item, Item::Line(Line::Package(_))));
        let already_in = inside.split('/').any(|segment| segment == folder);

        match current {
            Some(entry) if already_in && !in_package => {
                if is_directory_or_group(entry) {
                    InsertionPoint::Into(entry.id.clone())
                } else {
                    InsertionPoint::After(entry.id.clone())
                }
            }
            None | Some(_) => match directory_nearby(&lineage, folder) {
                Some(id) => InsertionPoint::Into(id),
                None => InsertionPoint::End,
            },
        }
    }

    pub(crate) fn is_in_the_pack(&self, addon: &AddonSource) -> bool {
        match addon {
            AddonSource::Modrinth(modrinth) => Entry::walk(&self.entries).any(|entry| {
                entry
                    .modrinth()
                    .is_some_and(|written| written.id == modrinth.id)
                    || self
                        .info(entry)
                        .is_some_and(|info| info.slug == modrinth.id)
            }),
            addon => holds(&self.entries, addon.kind(), &entry_name(addon)),
        }
    }

    pub(crate) fn destination_lineage(&self, place: &InsertionPoint, folder: &str) -> Vec<&Entry> {
        match place {
            InsertionPoint::Into(id) => Entry::lineage(&self.entries, id).unwrap_or_default(),
            InsertionPoint::Before(id) | InsertionPoint::After(id) => {
                let mut above = Entry::lineage(&self.entries, id).unwrap_or_default();
                above.pop();

                above
            }
            InsertionPoint::End if folder.is_empty() => Vec::new(),
            InsertionPoint::End => {
                let directories = Entry::directories_installing_to(&self.entries, folder);
                let found = directories.iter().find(|entry| {
                    let side = Entry::effective_side(&self.entries, &entry.id);

                    matches!(side, None | Some(Side::Both))
                });

                found
                    .and_then(|entry| Entry::lineage(&self.entries, &entry.id))
                    .unwrap_or_default()
            }
        }
    }

    pub(crate) fn destinations(&self, moving: Option<&EntryId>) -> Vec<Vec<&Entry>> {
        let moved_node = moving
            .and_then(|id| Entry::find(&self.entries, id))
            .map(Entry::node_name);
        let is_offered = |holder: &Entry| match moved_node {
            Some(node) => self.document.takes(holder).contains(&node),
            None => holder.is_a_directory(),
        };
        let is_offered_at_the_top =
            moved_node.is_none_or(|node| self.document.takes(&self.top).contains(&node));
        let mut found = if is_offered_at_the_top {
            vec![Vec::new()]
        } else {
            Vec::new()
        };
        folders_below(&self.entries, &[], moving, &is_offered, &mut found);

        found
    }

    pub(crate) fn can_be_moved_elsewhere(&self, entry: &Entry) -> bool {
        let held_by = self.folder_holding(&entry.id);
        let is_elsewhere =
            |lineage: &Vec<&Entry>| lineage.last().map(|folder| &folder.id) != held_by.as_ref();

        self.document.actions(entry).relocate
            && self.destinations(Some(&entry.id)).iter().any(is_elsewhere)
    }

    pub(crate) fn name_path(&self, id: &EntryId) -> Option<Vec<String>> {
        let mut paths = Vec::new();
        name_paths(&self.entries, &[], |_| true, &mut paths);

        paths
            .into_iter()
            .find(|(found, _)| found == id)
            .map(|(_, path)| path)
    }

    pub(crate) fn entry_at(&self, path: &[String]) -> Option<&Entry> {
        entry_at_name_path(&self.entries, path)
    }

    pub(crate) fn chosen_place(&self, destination: Option<&[String]>) -> Option<InsertionPoint> {
        let wanted = destination?;
        if wanted.is_empty() {
            return Some(InsertionPoint::End);
        }
        let mut paths = Vec::new();
        name_paths(&self.entries, &[], Entry::holds_entries, &mut paths);

        paths
            .into_iter()
            .find(|(_, path)| path == wanted)
            .map(|(id, _)| InsertionPoint::Into(id))
    }

    pub(crate) fn folder_receiving(&self, place: &InsertionPoint, folder: &str) -> Option<EntryId> {
        self.destination_lineage(place, folder)
            .last()
            .map(|entry| entry.id.clone())
    }

    pub(crate) fn folder_holding(&self, id: &EntryId) -> Option<EntryId> {
        let above = Entry::lineage(&self.entries, id).unwrap_or_default();

        above.iter().rev().nth(1).map(|folder| folder.id.clone())
    }
}

impl Ui {
    fn report(&mut self, added: &[NewAddon], unavailable: &[String], mut problems: Vec<String>) {
        let names: Vec<&str> = added.iter().map(|addon| addon.title.as_str()).collect();
        if !unavailable.is_empty() {
            problems.insert(0, format!("no version of {}", unavailable.join(", ")));
        }
        let mut parts = Vec::new();
        if !names.is_empty() {
            parts.push(self.icons().before(Icon::Add, &names.join(", ")));
        }
        let is_problem = !problems.is_empty();
        if is_problem {
            parts.push(self.icons().before(Icon::Error, &problems.join(", ")));
        }
        self.notice = Some(Notice {
            text: parts.join("  "),
            is_problem,
        });
    }
}

struct AskedPlan {
    generation: u64,
    refused: Option<String>,
}

fn place_beside(anchor: Option<&Entry>) -> InsertionPoint {
    match anchor {
        None => InsertionPoint::End,
        Some(entry) if is_directory_or_group(entry) => InsertionPoint::Into(entry.id.clone()),
        Some(entry) => InsertionPoint::After(entry.id.clone()),
    }
}

fn holds(entries: &[Entry], kind: AddonKind, name: &str) -> bool {
    Entry::walk(entries).any(|entry| entry.addon_kind() == Some(kind) && entry.name == name)
}

fn is_directory_or_group(entry: &Entry) -> bool {
    entry.is_a_directory() || entry.is_a_group()
}

fn folders_below<'a>(
    entries: &'a [Entry],
    above: &[&'a Entry],
    moving: Option<&EntryId>,
    is_offered: &dyn Fn(&Entry) -> bool,
    found: &mut Vec<Vec<&'a Entry>>,
) {
    for entry in entries {
        if !is_directory_or_group(entry) || moving == Some(&entry.id) {
            continue;
        }
        let mut here = above.to_vec();
        here.push(entry);
        if is_offered(entry) {
            found.push(here.clone());
        }
        folders_below(&entry.children, &here, moving, is_offered, found);
    }
}

fn directory_nearby(lineage: &[&Entry], folder: &str) -> Option<EntryId> {
    let is_section = |entry: &&&Entry| {
        entry.is_a_group() || entry.is_a_directory() && entry.inner_folder() == entry.folder
    };

    lineage.iter().rev().filter(is_section).find_map(|section| {
        let directories = Entry::directories_installing_to(&section.children, folder);

        directories.first().map(|directory| directory.id.clone())
    })
}
