use std::collections::HashMap;

use mcman_edit::{Edit, EditError, Entry, EntryId, EntryKind, NewAddon, Place};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::{
    Addition, AdditionRequest, Candidate, Found, Present, ProjectKind, SourceKind,
};
use mcman_types::Side;

use crate::{
    app::{changes::name_paths, App, ConfirmPage, Notice, Page, QuickAdd, SideOf},
    icons::Icon,
    worker::Command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConfirmRow {
    Into,
    Side,
    Add,
}

pub(crate) fn folder_for(source: SourceKind, kind: ProjectKind) -> &'static str {
    match source {
        SourceKind::File
        | SourceKind::Folder
        | SourceKind::PaperMc
        | SourceKind::Fabric
        | SourceKind::NeoForge
        | SourceKind::Forge => "",
        SourceKind::Hangar | SourceKind::Spigot => ProjectKind::Plugin.folder(),
        _ => kind.folder(),
    }
}

impl App {
    pub(crate) fn confirm_rows(&self) -> Vec<ConfirmRow> {
        let Page::Confirm(confirm) = self.page() else {
            return Vec::new();
        };
        let mut rows = vec![ConfirmRow::Into];
        if !self.document.side_choices().is_empty() {
            rows.push(ConfirmRow::Side);
        }
        if !matches!(confirm.plan, Some(Err(_))) {
            rows.push(ConfirmRow::Add);
        }

        rows
    }

    pub(crate) fn is_in_the_pack(&self, candidate: &Candidate) -> bool {
        match candidate {
            Candidate::Modrinth { project, slug, .. } => {
                holds_modrinth(&self.entries, [project.as_str(), slug.as_str()])
            }
            _ => holds(
                &self.entries,
                candidate.source_kind().addon_kind(),
                &candidate.entry_name(),
            ),
        }
    }

    pub(crate) fn ask_to_add(&mut self, found: Found, candidate: Candidate) {
        let selected = match self.document.side_choices().is_empty() {
            true => 1,
            false => 2,
        };
        self.open_page(Page::Confirm(Box::new(ConfirmPage {
            found,
            candidate,
            plan: None,
            generation: 0,
            side: None,
            selected,
            adds_when_planned: false,
        })));
        self.plan_again();
    }

    pub(crate) fn plan_again(&mut self) {
        let Page::Confirm(confirm) = self.page() else {
            return;
        };
        let candidate = confirm.candidate.clone();
        let generation = self.next_generation();
        let refused = self.send_plan(generation, candidate).err();

        if let Some(Page::Confirm(confirm)) = self.page_mut() {
            confirm.generation = generation;
            confirm.plan = refused.map(Err);
        }
    }

    fn send_plan(&mut self, generation: u64, candidate: Candidate) -> Result<Place, String> {
        let kind = self
            .add_page()
            .map(|add| add.kind)
            .ok_or_else(|| "nothing is being added".to_owned())?;
        let is_there = candidate.source_kind() != SourceKind::Modrinth
            && holds(
                &self.entries,
                candidate.source_kind().addon_kind(),
                &candidate.entry_name(),
            );
        if is_there {
            return Err(format!("{} is already there", candidate.title()));
        }
        let place = self.destination(candidate.install_folder(kind), candidate.source_kind());
        let present = |side| self.document.projects_present(&place, side);

        self.commands.push(Command::Plan {
            generation,
            request: Box::new(AdditionRequest {
                header: self.header_here().as_ref().clone(),
                kind,
                present: Present {
                    client: present(Side::Client),
                    server: present(Side::Server),
                    both: present(Side::Both),
                },
                manifest: self.file.path().to_owned(),
                listed_checksums: self.document.listed_checksums(),
                candidate,
            }),
        });

        Ok(place)
    }

    pub(crate) fn add_straight_away(&mut self, candidate: Candidate) {
        if self.busy.is_some() {
            return;
        }
        let generation = self.next_generation();

        match self.send_plan(generation, candidate.clone()) {
            Ok(place) => {
                self.quick_add = Some(QuickAdd {
                    generation,
                    place,
                    candidate,
                });
                self.busy = Some("adding");
            }
            Err(problem) => self.complain(problem),
        }
    }

    pub(crate) fn planned(&mut self, generation: u64, planned: Result<Addition, String>) {
        if let Some(quick) = self
            .quick_add
            .take_if(|quick| quick.generation == generation)
        {
            self.busy = None;
            match planned {
                Ok(addition) => self.add(addition, quick.place, None, quick.candidate),
                Err(error) => self.complain(error),
            }
            return;
        }
        let waiting = self.pages.iter_mut().find_map(|page| match page {
            Page::Confirm(confirm) if confirm.generation == generation => Some(confirm),
            _ => None,
        });
        let Some(confirm) = waiting else {
            return;
        };
        confirm.plan = Some(planned);
        let adds_now = confirm.adds_when_planned;
        confirm.adds_when_planned = false;

        let is_shown =
            matches!(self.page(), Page::Confirm(confirm) if confirm.generation == generation);
        if adds_now && is_shown {
            self.add_confirmed();
        }
    }

    pub(crate) fn activate_confirm_row(&mut self) {
        let Page::Confirm(confirm) = self.page() else {
            return;
        };
        match self.confirm_rows().get(confirm.selected) {
            Some(ConfirmRow::Add) => self.add_confirmed(),
            Some(ConfirmRow::Into) => self.choose_destination(),
            Some(ConfirmRow::Side) => {
                let written = Some(self.side_to_add());
                self.choose_side(SideOf::Addition, written);
            }
            None => {}
        }
    }

    pub(crate) fn side_to_add(&self) -> Option<Side> {
        let confirm = self.pages.iter().rev().find_map(|page| match page {
            Page::Confirm(confirm) => Some(confirm),
            _ => None,
        })?;

        confirm.side.unwrap_or_else(|| match &confirm.plan {
            Some(Ok(addition)) => addition.addons.first().and_then(|addon| addon.side),
            _ => confirm.candidate.side(),
        })
    }

    fn add_confirmed(&mut self) {
        let Some(Page::Confirm(confirm)) = self.page_mut() else {
            return;
        };
        let (addition, side, candidate) = match &confirm.plan {
            None => {
                confirm.adds_when_planned = true;
                return;
            }
            Some(Err(_)) => return,
            Some(Ok(addition)) => (addition.clone(), confirm.side, confirm.candidate.clone()),
        };
        let Some(kind) = self.add_page().map(|add| add.kind) else {
            return;
        };
        let place = self.destination(candidate.install_folder(kind), candidate.source_kind());
        self.back();
        self.add(addition, place, side, candidate);
    }

    fn chosen_destination(&self) -> Option<Option<EntryId>> {
        let wanted = self.add_page()?.destination.as_ref()?;
        if wanted.is_empty() {
            return Some(None);
        }
        let mut paths = Vec::new();
        name_paths(&self.entries, &[], Entry::holds_entries, &mut paths);

        paths
            .into_iter()
            .find(|(_, path)| path == wanted)
            .map(|(id, _)| Some(id))
    }

    pub(crate) fn destination(&self, folder: &str, source: SourceKind) -> Place {
        match self.chosen_destination() {
            Some(Some(id)) => Place::Into(id),
            Some(None) => Place::End,
            None => self.place_for(folder, source),
        }
    }

    pub(crate) fn destination_lineage(&self, place: &Place, folder: &str) -> Vec<&Entry> {
        match place {
            Place::Into(id) => lineage(&self.entries, id).unwrap_or_default(),
            Place::Before(id) | Place::After(id) => {
                let mut above = lineage(&self.entries, id).unwrap_or_default();
                above.pop();

                above
            }
            Place::End if folder.is_empty() => Vec::new(),
            Place::End => {
                let directories = Entry::directories_installing_to(&self.entries, folder);
                let side = |entry: &Entry| entry.side.own.or(entry.side.inherited);
                let found = directories
                    .iter()
                    .find(|entry| matches!(side(entry), None | Some(Side::Both)));

                found
                    .and_then(|entry| lineage(&self.entries, &entry.id))
                    .unwrap_or_default()
            }
        }
    }

    pub(crate) fn destinations(&self, moving: Option<&EntryId>) -> Vec<Vec<&Entry>> {
        let moved_node = moving
            .and_then(|id| Entry::find(&self.entries, id))
            .map(|moved| moved.node);
        let is_offered = |holder: &Entry| match moved_node {
            Some(node) => holder.takes.contains(&node),
            None => holder.kind == EntryKind::Directory,
        };
        let is_offered_at_the_top = moved_node.is_none_or(|node| self.top.takes.contains(&node));
        let mut found = match is_offered_at_the_top {
            true => vec![Vec::new()],
            false => Vec::new(),
        };
        folders_below(&self.entries, &[], moving, &is_offered, &mut found);

        found
    }

    pub(crate) fn destination_shown(&self) -> Option<EntryId> {
        let add = self.add_page()?;
        let folder = folder_for(add.source(), add.kind);
        let place = self.destination(folder, add.source());

        self.destination_lineage(&place, folder)
            .last()
            .map(|entry| entry.id.clone())
    }

    pub(crate) fn choose_destination(&mut self) {
        let is_shown = matches!(self.page(), Page::Destination { .. });
        if self.add_page().is_none() || self.is_browsing() || is_shown {
            return;
        }
        let shown = self.destination_shown();
        let selected = self
            .destinations(None)
            .iter()
            .position(|lineage| lineage.last().map(|entry| entry.id.clone()) == shown)
            .unwrap_or_default();

        self.open_page(Page::Destination {
            selected,
            moving: None,
        });
    }

    pub(crate) fn choose_new_folder(&mut self) {
        let Some(entry) = self
            .entry_on_page()
            .filter(|entry| self.can_be_moved_elsewhere(entry))
        else {
            return;
        };
        let held_by = self.folder_holding(&entry.id);
        let selected = self
            .destinations(Some(&entry.id))
            .iter()
            .position(|lineage| lineage.last().map(|folder| folder.id.clone()) == held_by)
            .unwrap_or_default();

        self.open_page(Page::Destination {
            selected,
            moving: Some(entry.id),
        });
    }

    pub(crate) fn can_be_moved_elsewhere(&self, entry: &Entry) -> bool {
        let held_by = self.folder_holding(&entry.id);
        let is_elsewhere =
            |lineage: &Vec<&Entry>| lineage.last().map(|folder| &folder.id) != held_by.as_ref();

        entry.actions.relocate && self.destinations(Some(&entry.id)).iter().any(is_elsewhere)
    }

    pub(crate) fn folder_holding(&self, id: &EntryId) -> Option<EntryId> {
        let above = lineage(&self.entries, id).unwrap_or_default();

        above.iter().rev().nth(1).map(|folder| folder.id.clone())
    }

    fn move_to_folder(&mut self, id: EntryId, folder: Option<EntryId>) {
        if folder == self.folder_holding(&id) {
            return;
        }
        let place = folder.map_or(Place::End, Place::Into);
        if let Some(moved) = self.edit(Edit::Move { id, place }) {
            self.reveal(&moved);
            if let Some(page) = self.entry_page_mut() {
                page.id = moved;
            }
        }
    }

    pub(crate) fn set_destination(&mut self) {
        let Page::Destination { selected, moving } = self.page() else {
            return;
        };
        let (selected, moving) = (*selected, moving.clone());
        let destinations = self.destinations(moving.as_ref());
        let Some(folder) = destinations.get(selected).map(|lineage| lineage.last()) else {
            return;
        };
        if let Some(id) = moving {
            let folder = folder.map(|entry| entry.id.clone());
            self.back();

            return self.move_to_folder(id, folder);
        }
        let header = self.header_of(folder.copied());
        let (path, inner_folder) = match folder {
            Some(entry) => {
                let mut paths = Vec::new();
                name_paths(&self.entries, &[], Entry::holds_entries, &mut paths);
                let path = paths.into_iter().find(|(id, _)| *id == entry.id);

                (path.map(|(_, path)| path), entry.inner_folder())
            }
            None => (Some(Vec::new()), String::new()),
        };
        self.back();
        let holds_only_downloads = self.document.holds_only_downloads();
        let is_searching = matches!(self.page(), Page::Add(_));
        if let Some(add) = self.add_page_mut() {
            add.destination = path;
            if is_searching {
                add.kind = ProjectKind::in_folder(&inner_folder, &header.loaders);
                add.offer(SourceKind::offered(&header, holds_only_downloads));
            }
        }
        match is_searching {
            true => self.search_again(),
            false => self.plan_again(),
        }
    }

    pub(crate) fn anchor(&self) -> Option<&Entry> {
        let rows = self.rows();
        let mut index = self.cursor;

        loop {
            let row = rows.get(index)?;
            if self.is_the_pack(&row.entry.id) {
                return None;
            }
            if !row.entry.kind.is_on_disk() {
                return Some(row.entry);
            }
            let parent = row.parent?;
            index = rows.iter().position(|row| row.entry.id == *parent)?;
        }
    }

    pub(crate) fn anchor_for_placing(&self) -> Option<&Entry> {
        let anchor = self.anchor()?;

        lineage(&self.entries, &anchor.id)?
            .into_iter()
            .find(|entry| entry.kind == EntryKind::Include)
            .or(Some(anchor))
    }

    fn place_for(&self, folder: &str, source: SourceKind) -> Place {
        match source {
            SourceKind::PaperMc | SourceKind::Fabric | SourceKind::NeoForge | SourceKind::Forge => {
                Place::End
            }
            SourceKind::File | SourceKind::Folder => self.place_beside_cursor(),
            _ => self.place_in(folder),
        }
    }

    fn place_beside_cursor(&self) -> Place {
        match self.anchor_for_placing() {
            None => Place::End,
            Some(entry) => match entry.kind {
                EntryKind::Directory | EntryKind::Group => Place::Into(entry.id.clone()),
                _ => Place::After(entry.id.clone()),
            },
        }
    }

    fn place_in(&self, folder: &str) -> Place {
        let current = self.anchor_for_placing();
        let lineage = current
            .and_then(|entry| lineage(&self.entries, &entry.id))
            .unwrap_or_default();
        let inside = current.map(Entry::inner_folder).unwrap_or_default();
        let in_package = lineage
            .iter()
            .rev()
            .skip(1)
            .any(|entry| entry.kind == EntryKind::Package);
        let already_in = inside.split('/').any(|segment| segment == folder);

        match current {
            Some(entry) if already_in && !in_package => match entry.kind {
                EntryKind::Directory | EntryKind::Group => Place::Into(entry.id.clone()),
                _ => Place::After(entry.id.clone()),
            },
            _ => match directory_nearby(&lineage, folder) {
                Some(id) => Place::Into(id),
                None => Place::End,
            },
        }
    }

    pub(crate) fn add(
        &mut self,
        mut addition: Addition,
        chosen_place: Place,
        side: Option<Option<Side>>,
        candidate: Candidate,
    ) {
        if let (Some(side), Some(primary)) = (side, addition.addons.first_mut()) {
            primary.side = side;
        }
        let before = self.document.duplicate();
        let mut places: HashMap<&str, Place> = HashMap::new();
        if let Some(primary) = addition.addons.first() {
            places.insert(primary.folder, chosen_place);
        }
        let mut added: Vec<NewAddon> = Vec::new();
        let mut first = None;
        let mut problems = Vec::new();

        for addon in addition.addons {
            let place = places.get(addon.folder).cloned().unwrap_or(Place::End);
            let edit = Edit::Add {
                place,
                addon: addon.clone(),
            };

            match self.document.apply(&edit) {
                Ok(id) => {
                    if let Some(id) = id {
                        first.get_or_insert_with(|| id.clone());
                        places.insert(addon.folder, Place::After(id));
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
            self.added.push(candidate);
        }
        self.reread();
        if let Some(id) = first {
            self.reveal(&id);
        }
        self.report(&added, addition.unavailable, problems);
    }

    fn report(&mut self, added: &[NewAddon], unavailable: Vec<String>, mut problems: Vec<String>) {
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

fn holds_modrinth(entries: &[Entry], names: [&str; 2]) -> bool {
    entries.iter().any(|entry| {
        entry
            .modrinth
            .as_ref()
            .is_some_and(|modrinth| names.contains(&modrinth.project.as_str()))
            || holds_modrinth(&entry.children, names)
    })
}

fn holds(entries: &[Entry], kind: AddonKind, name: &str) -> bool {
    entries.iter().any(|entry| {
        !entry.kind.is_on_disk() && entry.addon_kind() == Some(kind) && entry.name == name
            || holds(&entry.children, kind, name)
    })
}

pub(crate) fn lineage<'a>(entries: &'a [Entry], id: &EntryId) -> Option<Vec<&'a Entry>> {
    entries.iter().find_map(|entry| {
        if entry.id == *id {
            return Some(vec![entry]);
        }
        let mut below = lineage(&entry.children, id)?;
        below.insert(0, entry);

        Some(below)
    })
}

fn folders_below<'a>(
    entries: &'a [Entry],
    above: &[&'a Entry],
    moving: Option<&EntryId>,
    is_offered: &dyn Fn(&Entry) -> bool,
    found: &mut Vec<Vec<&'a Entry>>,
) {
    for entry in entries {
        let holds_folders = matches!(entry.kind, EntryKind::Directory | EntryKind::Group);
        if !holds_folders || moving == Some(&entry.id) {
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
    let is_section = |entry: &&&Entry| match entry.kind {
        EntryKind::Group => true,
        EntryKind::Directory => entry.inner_folder() == entry.folder,
        _ => false,
    };

    lineage.iter().rev().filter(is_section).find_map(|section| {
        let directories = Entry::directories_installing_to(&section.children, folder);

        directories.first().map(|directory| directory.id.clone())
    })
}
