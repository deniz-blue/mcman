use std::collections::{hash_map::Entry as Slot, HashMap};

use mcman_edit::Entry;
use mcman_editing::{
    describe::{self, listed_addons, Descriptions},
    lookup::{look_up, VersionsByEntry},
};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use mcman_resolve::modrinth_versions::identify_files;

use crate::{
    app::{looked_up::Lookup, App},
    worker::message,
};

impl App {
    pub(crate) fn look_up(&mut self) {
        let header = self.pack.header.clone();
        let entries = self.pack.entries.clone();
        self.jobs.ask_then(
            move |ctx| async move { look_up(&ctx, &header, &entries).await.map_err(message) },
            App::looked_up,
        );
    }

    fn looked_up(&mut self, found: Result<VersionsByEntry, String>) {
        match found {
            Ok(projects) => {
                self.pack.looked_up.versions.extend(projects);
                self.redraw_disk();
            }
            Err(error) => self.ui.complain(error),
        }
    }

    pub(crate) fn identify_files(&mut self) {
        self.pack
            .document
            .identify_files(&self.pack.looked_up.identified);
        let mut hashes = self.pack.document.hashes_to_identify();
        hashes.retain(|hash| self.pack.looked_up.asked_to_identify.insert(hash.clone()));

        if !hashes.is_empty() {
            self.jobs.ask_then(
                move |ctx| async move { identify_files(&ctx, &hashes).await.map_err(message) },
                App::files_identified,
            );
        }
    }

    fn files_identified(&mut self, found: Result<HashMap<String, ModrinthAddon>, String>) {
        let found = match found {
            Ok(found) => found,
            Err(error) => return self.ui.complain(error),
        };
        self.pack.looked_up.identified.extend(found);
        self.pack
            .document
            .identify_files(&self.pack.looked_up.identified);
        for (document, _) in &mut self.pack.history {
            document.identify_files(&self.pack.looked_up.identified);
        }
        self.reread();
    }

    pub(crate) fn describe_new_rows(&mut self) {
        let mut new = Vec::new();
        for addon in Entry::walk(&self.pack.entries).filter_map(Entry::addon) {
            if let Slot::Vacant(slot) = self.pack.looked_up.descriptions.entry(addon.project_only())
            {
                slot.insert(None);
                new.push(addon.clone());
            }
        }
        let asked = new
            .iter()
            .map(|addon| (addon.project_only(), Lookup::WithTheRows));
        self.pack.looked_up.lookups.extend(asked);

        if !new.is_empty() {
            self.jobs.ask_then(
                move |ctx| async move { listed_addons(&ctx, &new).await },
                App::described,
            );
        }
    }

    pub(crate) fn describe_in_full(&mut self, addon: AddonSource) {
        self.jobs.ask_then(
            move |ctx| async move { describe::all(&ctx, std::slice::from_ref(&addon)).await },
            App::described,
        );
    }

    fn described(&mut self, descriptions: Descriptions) {
        for key in descriptions.keys() {
            self.pack.looked_up.lookups.remove(key);
        }
        self.pack.looked_up.descriptions.extend(descriptions);
        self.redraw_disk();
    }
}
