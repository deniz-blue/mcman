use mcman_edit::{Entry, EntryId, EntryKind, Field, FieldKind};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::{PackFile, SourceKind};

use crate::app::{project_of, App};

const CHECKSUMS: [&str; 3] = ["sha1", "sha256", "sha512"];
const ADDON_FIELDS_SELDOM_SET: [&str; 4] = ["loader", "files", "classifier", "extension"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageRow {
    Problem(String),
    From(String),
    Version(&'static str),
    Side,
    Folder,
    Field(Field),
    Overwrite,
    NeededBy(EntryId, String),
    Info(&'static str, String),
    Site(SourceKind),
    Remove,
}

impl PageRow {
    pub(crate) fn is_selectable(&self, entry: &Entry) -> bool {
        match self {
            Self::Problem(_) | Self::Info(..) => false,
            Self::From(_) => entry.kind != EntryKind::CopiedFolder,
            _ => true,
        }
    }
}

fn is_listed(field: &Field) -> bool {
    let name = field.name.as_str();
    let is_seldom_set = field.kind == FieldKind::Number
        || ADDON_FIELDS_SELDOM_SET.contains(&name)
        || CHECKSUMS.contains(&name);

    field.value.is_some() || !is_seldom_set
}

fn is_of_your_own_files(entry: &Entry) -> bool {
    matches!(
        entry.addon_kind(),
        Some(AddonKind::File | AddonKind::Folder)
    )
}

fn is_an_addon(entry: &Entry) -> bool {
    entry.addon_kind().is_some() || entry.kind == EntryKind::Addon
}

fn node_rows(entry: &Entry) -> Vec<PageRow> {
    let problem = entry.problem.clone().map(PageRow::Problem);
    let is_unwritten_checksum =
        |field: &Field| field.value.is_none() && CHECKSUMS.contains(&field.name.as_str());
    let fields = entry
        .fields
        .iter()
        .filter(|field| !is_unwritten_checksum(field));

    problem
        .into_iter()
        .chain(fields.cloned().map(PageRow::Field))
        .chain(entry.actions.remove.then_some(PageRow::Remove))
        .collect()
}

impl App {
    fn pack_rows(&self, pack: &Entry) -> Vec<PageRow> {
        let problems = self.problems.iter().cloned().map(PageRow::Problem);
        let fields = pack.fields.iter().cloned().map(PageRow::Field);
        let format = match self.file {
            PackFile::Manifest(_) => "mcman",
            PackFile::Packwiz(_) => "packwiz",
        };
        let info = [
            PageRow::Info("format", format.to_owned()),
            PageRow::Info("file", self.file_path().display().to_string()),
        ];

        problems.chain(fields).chain(info).collect()
    }

    fn addon_rows(&self, entry: &Entry) -> Vec<PageRow> {
        let remove = entry.actions.remove.then_some(PageRow::Remove);
        if let Some(problem) = &entry.problem {
            let problem = PageRow::Problem(problem.clone());

            return std::iter::once(problem).chain(remove).collect();
        }
        let mut rows = Vec::new();

        if is_of_your_own_files(entry) {
            rows.push(PageRow::From(entry.name.clone()));
        }
        rows.extend(entry.version_field.map(PageRow::Version));
        rows.extend(entry.actions.set_side.then_some(PageRow::Side));
        rows.extend(entry.actions.relocate.then_some(PageRow::Folder));
        let listed = entry.fields.iter().filter(|field| is_listed(field));
        rows.extend(listed.cloned().map(PageRow::Field));
        let says_overwrite = entry.overwrite.own.or(entry.overwrite.inherited).is_some();
        if is_of_your_own_files(entry) || says_overwrite {
            rows.push(PageRow::Overwrite);
        }
        let needing = self.entries_needing(entry).into_iter();
        rows.extend(needing.map(|(id, name)| PageRow::NeededBy(id, name)));
        rows.extend(project_of(entry).map(|(source, _)| PageRow::Site(source)));
        rows.extend(remove);

        rows
    }

    pub(crate) fn rows_of_page(&self, entry: &Entry) -> Vec<PageRow> {
        match entry.kind {
            EntryKind::Pack => self.pack_rows(entry),
            _ if is_an_addon(entry) => self.addon_rows(entry),
            _ => node_rows(entry),
        }
    }

    pub(crate) fn selectable_page_rows(&self) -> Vec<PageRow> {
        let Some(entry) = self.entry_on_page() else {
            return Vec::new();
        };
        let mut rows = self.rows_of_page(&entry);
        rows.retain(|row| row.is_selectable(&entry));

        rows
    }
}
