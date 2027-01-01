use mcman_edit::{introduced_problems, kdl::KdlPack, Edit, EntryId, PackDocument};
use tui_input::Input;

use super::{NameToType, Naming};
use crate::app::{changes::problem_line, new_node::build_path, pages::Page, App};

impl App {
    pub(crate) fn naming(&self) -> Option<&Naming> {
        match self.page()? {
            Page::Naming(naming) => Some(naming),
            _ => None,
        }
    }

    pub(crate) fn ask_for_the_name(
        &mut self,
        node: &'static str,
        id: EntryId,
        undo_to: usize,
        wanted: NameToType,
    ) {
        self.open_page(Page::Naming(Box::new(Naming {
            id,
            node,
            input: Input::new(wanted.already_typed),
            folders: wanted.folders,
            field: wanted.field,
            when_empty: wanted.when_empty,
            moved_to: None,
            undo_to,
        })));
    }

    pub(crate) fn create_suggested(&mut self, index: usize) {
        let path = self
            .naming()
            .and_then(|naming| naming.suggested_path(index));
        if let Some(path) = path {
            self.write_name(&path);
        }
    }

    pub(crate) fn write_name(&mut self, name: &str) {
        let Some(naming) = self.naming() else {
            return;
        };
        let (id, field, undo_to) = (naming.id.clone(), naming.field.clone(), naming.undo_to);
        let Some(entry) = self.pack.entry_by_id(&id) else {
            return;
        };
        let fields = self.pack.document.fields(&entry.id);
        let written = |name: &str| {
            fields
                .iter()
                .find(|field| field.name == name)?
                .value
                .clone()
        };
        let old = written(&field);

        if old.as_deref() != Some(name) {
            let was_built_from_the_name = written("path")
                .zip(old)
                .is_some_and(|(path, old)| path == build_path(&old));
            let set = |field: &str, value: String| Edit::SetField {
                id: id.clone(),
                name: field.to_owned(),
                value: Some(value.into()),
            };
            if self.edit(&set(&field, name.to_owned())).is_none() {
                return;
            }
            if was_built_from_the_name {
                self.edit(&set("path", build_path(name)));
            }
        }
        let Some((before, _)) = self.pack.history.get(undo_to) else {
            return;
        };
        if let Some(after) = self.pack.document.manifest() {
            let known = before.manifest().map(KdlPack::problems).unwrap_or_default();
            let mistakes = introduced_problems(known, after.problems());
            if let Some(mistake) = mistakes.first() {
                let mistake = problem_line(after, mistake);

                return self.ui.complain(mistake);
            }
        }
        self.pack.history.truncate(undo_to + 1);
        self.pages.pop();
        self.tree.reveal(&self.pack, &id);
    }

    pub(crate) fn take_back_the_unnamed(&mut self, undo_to: usize) {
        self.pack.history.truncate(undo_to + 1);
        if let Some((document, cursor)) = self.pack.history.pop() {
            self.pack.document = document;
            self.tree.cursor = cursor;
            self.reread();
        }
    }

    pub(crate) fn document_as_kept(&self) -> &dyn PackDocument {
        let before = self.pages.iter().find_map(|page| match page {
            Page::Naming(naming) => self.pack.history.get(naming.undo_to),
            _ => None,
        });

        before.map_or(self.pack.document.as_ref(), |(before, _)| before.as_ref())
    }
}
