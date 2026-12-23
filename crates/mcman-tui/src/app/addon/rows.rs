use mcman_edit::{Entry, EntryId, EntryKind, Field, FieldKind};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::SourceKind;

use crate::app::{project_of, App};

const SHOWN_ONLY_WHEN_WRITTEN: [&str; 7] = [
    "loader",
    "files",
    "classifier",
    "extension",
    "sha1",
    "sha256",
    "sha512",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AddonRow {
    Problem(String),
    From(String),
    Version(&'static str),
    Side,
    Folder,
    Field(Field),
    Overwrite,
    NeededBy(EntryId, String),
    Site(SourceKind),
    Remove,
}

impl AddonRow {
    pub(crate) fn is_selectable(&self, entry: &Entry) -> bool {
        match self {
            Self::Problem(_) => false,
            Self::From(_) => entry.kind != EntryKind::CopiedFolder,
            _ => true,
        }
    }
}

fn is_listed(field: &Field) -> bool {
    let is_seldom_set =
        field.kind == FieldKind::Number || SHOWN_ONLY_WHEN_WRITTEN.contains(&field.name);

    field.value.is_some() || !is_seldom_set
}

fn is_of_your_own_files(entry: &Entry) -> bool {
    matches!(
        entry.addon_kind(),
        Some(AddonKind::File | AddonKind::Folder)
    )
}

impl App {
    pub(crate) fn addon_rows(&self, entry: &Entry) -> Vec<AddonRow> {
        let remove = entry.actions.remove.then_some(AddonRow::Remove);
        if let Some(problem) = &entry.problem {
            let problem = AddonRow::Problem(problem.clone());

            return std::iter::once(problem).chain(remove).collect();
        }
        let mut rows = Vec::new();

        if is_of_your_own_files(entry) {
            rows.push(AddonRow::From(entry.name.clone()));
        }
        rows.extend(entry.version_field.map(AddonRow::Version));
        rows.extend(entry.actions.set_side.then_some(AddonRow::Side));
        rows.extend(entry.actions.relocate.then_some(AddonRow::Folder));
        let listed = entry.fields.iter().filter(|field| is_listed(field));
        rows.extend(listed.cloned().map(AddonRow::Field));
        let says_overwrite = entry.overwrite.own.or(entry.overwrite.inherited).is_some();
        if is_of_your_own_files(entry) || says_overwrite {
            rows.push(AddonRow::Overwrite);
        }
        let needing = self.entries_needing(entry).into_iter();
        rows.extend(needing.map(|(id, name)| AddonRow::NeededBy(id, name)));
        rows.extend(project_of(entry).map(|(source, _)| AddonRow::Site(source)));
        rows.extend(remove);

        rows
    }

    pub(crate) fn selectable_addon_rows(&self) -> Vec<AddonRow> {
        let Some(entry) = self.addon_shown() else {
            return Vec::new();
        };
        let mut rows = self.addon_rows(&entry);
        rows.retain(|row| row.is_selectable(&entry));

        rows
    }
}
