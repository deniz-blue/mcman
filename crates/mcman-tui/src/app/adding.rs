use mcman_editing::addable::kinds_offered;
use std::collections::HashMap;

use mcman_edit::{Edit, EditError, Entry, EntryId, InsertionPoint};
use mcman_editing::{
    additions::{plan_addition, PlannedAddon, PlannedAddons},
    find::SearchResult,
};
use mcman_model::{
    addons::{AddonKind, AddonSource},
    project_kind::ProjectKind,
};

use crate::{
    app::{
        changes::{name_path, name_paths},
        jobs::{Awaited, QuickAdd},
        pages::{AddChoices, FolderFor},
        AddPage, App, ConfirmPage, DestinationPage, Page, SideSetting,
    },
    worker::message,
};

impl App {
    pub(crate) fn ask_to_add(&mut self, found: SearchResult, addon: AddonSource) {
        let selected = if self.pack.document.side_choices().is_empty() {
            1
        } else {
            2
        };
        let add_choices = self.add_choices();
        let asked = self.ask_for_a_plan(&found.project.title, addon.clone(), &add_choices);
        let mut confirm = ConfirmPage {
            found,
            addon,
            add_choices,
            plan: None,
            awaited: Awaited::default(),
            side: None,
            selected,
            adds_when_planned: false,
        };
        confirm.await_plan(asked);
        self.open_page(Page::Confirm(Box::new(confirm)));
    }

    pub(crate) fn add_choices(&self) -> AddChoices {
        let beside = self
            .tree
            .anchor_for_placing(&self.pack)
            .and_then(|anchor| name_path(&self.pack.entries, &anchor.id));
        let add = self.add_page();

        AddChoices {
            kind: add.map_or(ProjectKind::Mod, |add| add.kind),
            source: add.map_or(AddonKind::Modrinth, AddPage::source),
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
        let (title, addon) = (confirm.found.project.title.clone(), confirm.addon.clone());
        let add_choices = confirm.add_choices.clone();
        let asked = self.ask_for_a_plan(&title, addon, &add_choices);

        if let Some(Page::Confirm(confirm)) = self.pages.last_mut() {
            confirm.await_plan(asked);
        }
    }

    fn ask_for_a_plan(
        &mut self,
        title: &str,
        addon: AddonSource,
        add_choices: &AddChoices,
    ) -> Result<Awaited<Result<PlannedAddons, String>>, String> {
        if self.add_page().is_none() {
            return Err("nothing is being added".to_owned());
        }
        let source = addon.kind();
        let is_there = || Entry::has_addon(&self.pack.entries, &addon);
        if source != AddonKind::Modrinth && is_there() {
            return Err(format!("{title} is already there"));
        }
        let kind = add_choices.kind;
        let folder = kind.install_folder(source);
        let place = add_choices.place(&self.pack, folder, source);
        let document = self.pack.document.duplicate();

        Ok(self.jobs.ask_while_awaited(move |ctx| async move {
            let planned = plan_addition(&ctx, document.as_ref(), &addon, &place, kind);
            planned.await.map_err(message)
        }))
    }

    pub(crate) fn add_straight_away(&mut self, title: &str, addon: AddonSource) {
        if self.jobs.busy.is_some() {
            return;
        }
        let add_choices = self.add_choices();

        match self.ask_for_a_plan(title, addon.clone(), &add_choices) {
            Ok(awaited) => {
                self.jobs.quick_add = Some(QuickAdd {
                    awaited,
                    add_choices,
                    addon,
                });
                self.jobs.busy = Some("adding");
            }
            Err(problem) => self.ui.complain(problem),
        }
    }

    pub(super) fn receive_quick_add(&mut self) {
        let arrived = self
            .jobs
            .quick_add
            .as_mut()
            .and_then(|quick| quick.awaited.take_if_arrived());
        let Some(planned) = arrived else {
            return;
        };
        let Some(quick) = self.jobs.quick_add.take() else {
            return;
        };
        self.jobs.busy = None;
        match planned {
            Ok(planned) => {
                let mut choices = quick.add_choices;
                choices.take_the_kind_of(&planned);
                let source = quick.addon.kind();
                let folder = choices.kind.install_folder(source);
                let place = choices.place(&self.pack, folder, source);
                self.add(planned, place, None, quick.addon);
            }
            Err(error) => self.ui.complain(error),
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
        let selected = DestinationPage::offered(&self.pack, None)
            .iter()
            .position(|lineage| lineage.last().map(|entry| entry.id.clone()) == shown)
            .unwrap_or_default();

        self.open_page(Page::Destination(Box::new(DestinationPage {
            selected,
            picking: FolderFor::Addition(add_choices),
        })));
    }

    pub(crate) fn choose_new_folder(&mut self, entry: &Entry) {
        if !DestinationPage::can_move(&self.pack, entry) {
            return;
        }
        let held_by = Entry::holder_of(&self.pack.entries, &entry.id);
        let selected = DestinationPage::offered(&self.pack, Some(&entry.id))
            .iter()
            .position(|lineage| lineage.last().map(|folder| folder.id.clone()) == held_by)
            .unwrap_or_default();

        self.open_page(Page::Destination(Box::new(DestinationPage {
            selected,
            picking: FolderFor::Moved(entry.id.clone()),
        })));
    }

    fn move_to_folder(&mut self, id: EntryId, folder: Option<EntryId>) {
        if folder == Entry::holder_of(&self.pack.entries, &id) {
            return;
        }
        let place = folder.map_or(InsertionPoint::InFolder(""), InsertionPoint::Into);
        if let Some(moved) = self.edit(&Edit::Move { id, place }) {
            self.tree.reveal(&self.pack, &moved);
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
                add.offer(kinds_offered(&header, holds_only_downloads));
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
        let mut addons: Vec<PlannedAddon> = planned.into_iter().flatten().collect();
        if let (Some(SideSetting(side)), Some(primary)) = (side, addons.first_mut()) {
            primary.addition.addon.meta.side = side;
        }
        let before = self.pack.document.duplicate();
        let mut places: HashMap<&str, InsertionPoint> = HashMap::new();
        if let Some(primary) = addons.first() {
            places.insert(primary.install_folder(), chosen_place);
        }
        let mut added: Vec<PlannedAddon> = Vec::new();
        let mut first = None;
        let mut problems = Vec::new();

        for planned in addons {
            let folder = planned.install_folder();
            let place = places
                .get(folder)
                .cloned()
                .unwrap_or(InsertionPoint::InFolder(folder));
            let edit = Edit::Add {
                place,
                addition: Box::new(planned.addition.clone()),
            };

            match self.pack.document.apply(&edit) {
                Ok(id) => {
                    if let Some(id) = id {
                        first.get_or_insert_with(|| id.clone());
                        places.insert(folder, InsertionPoint::After(id));
                    }
                    added.push(planned);
                }
                Err(EditError::AlreadyExists(path)) => {
                    problems.push(format!("{path} is there for another side"));
                }
                Err(error) => problems.push(error.to_string()),
            }
        }
        if !added.is_empty() {
            self.remember(before);
            self.pack.added_while_searching.push(source);
        }
        self.reread();
        if let Some(id) = first {
            self.tree.reveal(&self.pack, &id);
        }
        self.ui.report(&added, &unavailable, problems);
    }
}
