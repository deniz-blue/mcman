use mcman_edit::{Edit, Entry, EntryId, InsertionPoint};

use super::TreeKey;
use crate::{
    app::{App, DetailsPage, Page, PreviewPage},
    file_preview::PreviewedFile,
    view::text::TextScroll,
    worker::{DiskRead, WorkerRequest},
};

impl App {
    pub(crate) fn press_on_the_tree(&mut self, key: TreeKey) {
        if self.jobs.busy.is_some() {
            return;
        }
        let has_panel = self.has_panel();
        let request = match key {
            TreeKey::PutDown => return self.put_down(),
            TreeKey::Open => self.tree.unfold_or_step_in(&self.pack, has_panel),
            TreeKey::Close => self.tree.fold_or_step_out(&self.pack),
            TreeKey::Cancel => return self.tree.cancel(&self.pack),
            TreeKey::Enter => self.tree.fold_or_open(&self.pack),
            TreeKey::Move(code) => return self.move_by_key(code),
        };
        self.carry_out(request);
    }

    pub(crate) fn fold(&mut self, folders: &[EntryId]) {
        let line = self.tree.line_to_the_cursor(&self.pack);
        self.set_all_open(folders, false);
        self.tree.move_to_the_nearest_of(&self.pack, &line);
    }

    pub(crate) fn unfold(&mut self, folders: &[EntryId]) {
        let current = self.tree.current(&self.pack).map(|entry| entry.id.clone());
        self.set_all_open(folders, true);
        if let Some(id) = current {
            self.tree.reveal(&self.pack, &id);
        }
    }

    pub(crate) fn put_down(&mut self) {
        let Some(id) = self.tree.held.take() else {
            return;
        };
        let held = Entry::find(&self.pack.entries, &id).map_or("", |entry| entry.node_name());
        let place = self.tree.place_for(&self.pack, held);

        if matches!(&place, InsertionPoint::Into(target) | InsertionPoint::After(target) if *target == id)
        {
            return;
        }
        if let Some(moved) = self.edit(&Edit::Move { id, place }) {
            self.tree.reveal(&self.pack, &moved);
        }
    }

    pub(crate) fn open_row(&mut self) {
        let Some(entry) = self.tree.current(&self.pack) else {
            return;
        };
        let id = entry.id.clone();
        if self.pack.has_its_own_page(entry) {
            return self.open_entry(id);
        }
        match self
            .previewed_file(entry)
            .filter(|_| !entry.holds_entries())
        {
            Some(file) => self.preview(id, file),
            None => self.open_page(Page::Details(Box::new(DetailsPage {
                id,
                scroll: TextScroll::default(),
            }))),
        }
    }

    pub(crate) fn preview(&mut self, id: EntryId, file: PreviewedFile) {
        self.jobs
            .ask(WorkerRequest::Disk(DiskRead::Preview(file.clone())));
        self.open_page(Page::Preview(Box::new(PreviewPage {
            id,
            file,
            content: None,
            scroll: TextScroll::default(),
        })));
    }
}
