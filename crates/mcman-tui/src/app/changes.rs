use mcman_edit::{Edit, EditError, Entry, EntryId, PackDocument, Release};
use mcman_ops::editing::EntryKey;

use crate::{
    app::{App, Mode},
    worker::Command,
};

impl App {
    pub(crate) fn look_up(&mut self) {
        self.commands.push(Command::LookUp {
            header: self.header.clone(),
            entries: self.entries.clone(),
        });
    }

    pub(crate) fn edit(&mut self, edit: Edit) -> Option<EntryId> {
        let before = self.document.duplicate();

        match self.document.apply(&edit) {
            Ok(id) => {
                self.remember(before);
                self.reread();
                id
            }
            Err(error) => {
                self.complain(&error);
                None
            }
        }
    }

    pub(crate) fn remember(&mut self, before: Box<dyn PackDocument>) {
        self.history.push((before, self.cursor));
    }

    fn read_entries(&self) -> Vec<Entry> {
        let mut entries = self.document.entries();
        self.locked.fill(&mut entries);

        entries
    }

    pub(crate) fn complain(&mut self, error: &EditError) {
        self.status = Some(error.to_string());
    }

    pub(crate) fn reread(&mut self) {
        self.entries = self.read_entries();
        self.header = self.document.header();
        let rows = self.rows().len();
        self.cursor = self.cursor.min(rows.saturating_sub(1));

        let unknown = self.any_unknown(&self.entries);
        if unknown {
            self.look_up();
        }
    }

    fn any_unknown(&self, entries: &[Entry]) -> bool {
        entries.iter().any(|entry| {
            EntryKey::of(entry).is_some_and(|key| !self.projects.contains_key(&key))
                || self.any_unknown(&entry.children)
        })
    }

    pub(crate) fn undo(&mut self) {
        match self.history.pop() {
            Some((document, cursor)) => {
                self.document = document;
                self.cursor = cursor;
                self.marks.clear();
                self.held = None;
                self.reread();
            }
            None => self.status = Some("nothing to undo".to_owned()),
        }
    }

    pub(crate) fn chosen(&self) -> Vec<EntryId> {
        match self.marks.is_empty() {
            true => self
                .current()
                .map(|entry| entry.id.clone())
                .into_iter()
                .collect(),
            false => self.marks.iter().cloned().collect(),
        }
    }

    pub(crate) fn newer(&self, entry: &Entry) -> Option<Release> {
        let release = self.info(entry)?.newer.clone()?;

        (entry.version.as_deref() != Some(release.version_number.as_str())).then_some(release)
    }

    pub(crate) fn update(&mut self) {
        let updates: Vec<(EntryId, Release)> = self
            .chosen()
            .into_iter()
            .filter_map(|id| {
                let entry = Entry::find(&self.entries, &id)?;
                let release = self.newer(&entry).filter(|_| entry.actions.update)?;

                Some((id, release))
            })
            .collect();

        if updates.is_empty() {
            self.status = Some("nothing newer".to_owned());
            return;
        }
        let before = self.document.duplicate();
        let count = updates.len();

        for (id, release) in updates {
            if let Err(error) = self.document.apply(&Edit::SetVersion { id, release }) {
                self.complain(&error);
            }
        }
        self.remember(before);
        self.marks.clear();
        self.reread();
        self.status = Some(format!("{count} updated"));
    }

    pub(crate) fn remove(&mut self) {
        let mut ids = self.chosen();
        ids.sort_by_key(|id| std::cmp::Reverse(sort_key(id)));
        let before = self.document.duplicate();
        let mut removed = 0;

        for id in ids {
            match self.document.apply(&Edit::Remove { id }) {
                Ok(_) => removed += 1,
                Err(error) => self.complain(&error),
            }
        }
        if removed > 0 {
            self.remember(before);
            self.marks.clear();
            self.reread();
        }
    }

    pub(crate) fn save(&mut self) {
        if !self.is_unsaved() {
            self.status = Some("nothing to save".to_owned());
            return;
        }
        self.busy = Some("preparing");
        self.commands.push(Command::PlanSave {
            file: self.file.clone(),
            document: self.document.duplicate(),
        });
    }

    pub(crate) fn confirm_save(&mut self) {
        if let Mode::Diff { plan, .. } = std::mem::replace(&mut self.mode, Mode::Tree) {
            self.busy = Some("saving");
            self.commands.push(Command::Save {
                file: self.file.clone(),
                plan,
            });
        }
    }
}

fn sort_key(id: &EntryId) -> Vec<(usize, String)> {
    id.0.split('/')
        .map(|part| (part.parse().unwrap_or_default(), part.to_owned()))
        .collect()
}
