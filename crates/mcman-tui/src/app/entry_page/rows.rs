use mcman_edit::{Entry, EntryId, EntryKind, Field, FieldKind};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::PackFile;

use crate::app::{disk_path as path_of, is_a_client_target, project_of, App};

const CHECKSUMS: [&str; 3] = ["sha1", "sha256", "sha512"];
const ADDON_FIELDS_SELDOM_SET: [&str; 4] = ["loader", "files", "classifier", "extension"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageRow {
    Problem(String),
    From(String),
    Version(&'static str),
    Minecraft(Box<Entry>),
    Side,
    Field(Field),
    Overwrite,
    NeededBy(EntryId, String),
    Info(&'static str, String),
    Source { kind: AddonKind, has_page: bool },
    Move,
    Remove,
    OpenInEditor,
    Update(String),
    UpdateAll(usize),
    Gets(String),
    Play,
    Build,
}

impl PageRow {
    pub(crate) fn is_selectable(&self, entry: &Entry) -> bool {
        match self {
            Self::Problem(_) | Self::Info(..) => false,
            Self::Source { has_page, .. } => *has_page,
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

fn source_row(entry: &Entry) -> Option<PageRow> {
    let kind = entry.addon_kind()?;
    let has_page = project_of(entry).is_some();

    Some(PageRow::Source { kind, has_page })
}

fn field_rows(entry: &Entry) -> impl Iterator<Item = PageRow> + '_ {
    let is_unwritten_checksum =
        |field: &&Field| field.value.is_none() && CHECKSUMS.contains(&field.name.as_str());

    entry
        .fields
        .iter()
        .filter(move |field| !is_unwritten_checksum(field))
        .cloned()
        .map(PageRow::Field)
}

fn node_rows(entry: &Entry) -> Vec<PageRow> {
    let problem = entry.problem.clone().map(PageRow::Problem);

    problem
        .into_iter()
        .chain(field_rows(entry))
        .chain(entry.actions.remove.then_some(PageRow::Remove))
        .collect()
}

impl App {
    fn target_rows(&self, target: &Entry) -> Vec<PageRow> {
        let mut rows = node_rows(target);
        let gets = PageRow::Gets(self.summary_of_what_it_gets(&target.id));
        let above_remove = rows
            .iter()
            .position(|row| matches!(row, PageRow::Remove))
            .unwrap_or(rows.len());
        let mut added = vec![gets];
        if matches!(self.file, PackFile::Manifest(_)) {
            added.extend(is_a_client_target(target).then_some(PageRow::Play));
            added.push(PageRow::Build);
        }
        rows.splice(above_remove..above_remove, added);

        rows
    }

    fn pack_rows(&self, pack: &Entry) -> Vec<PageRow> {
        let problems = self.problems.iter().cloned().map(PageRow::Problem);
        let fields = pack.fields.iter().cloned().map(PageRow::Field);
        let minecraft = self.minecraft_in_the_title().cloned().map(Box::new);
        let (format, made_for) = match self.file {
            PackFile::Manifest(_) => ("mcman", Vec::new()),
            PackFile::Packwiz(_) => {
                let minecraft = self.header.minecraft.clone();
                let loader = self.header.loaders.join(", ");

                (
                    "packwiz",
                    vec![("minecraft", minecraft), ("loader", Some(loader))],
                )
            }
        };
        let made_for = made_for
            .into_iter()
            .filter_map(|(label, value)| Some(PageRow::Info(label, value?)));
        let updatable = self.updatable().len();
        let info = [
            PageRow::Info("format", format.to_owned()),
            PageRow::Info("file", self.file_path().display().to_string()),
        ];

        problems
            .chain(fields)
            .chain(minecraft.map(PageRow::Minecraft))
            .chain((updatable > 0).then_some(PageRow::UpdateAll(updatable)))
            .chain(made_for)
            .chain(info)
            .collect()
    }

    fn addon_rows(&self, entry: &Entry) -> Vec<PageRow> {
        let remove = entry.actions.remove.then_some(PageRow::Remove);
        let source = source_row(entry);
        if let Some(problem) = &entry.problem {
            let problem = PageRow::Problem(problem.clone());

            return std::iter::once(problem)
                .chain(source)
                .chain(remove)
                .collect();
        }
        let mut rows: Vec<PageRow> = source.into_iter().collect();

        if is_of_your_own_files(entry) {
            rows.push(PageRow::From(entry.name.clone()));
        }
        rows.extend(entry.version_field.map(PageRow::Version));
        let newer = self.newer(entry).filter(|_| entry.actions.update);
        rows.extend(newer.map(|release| PageRow::Update(release.version_number)));
        rows.extend(entry.actions.set_side.then_some(PageRow::Side));
        let listed = entry.fields.iter().filter(|field| is_listed(field));
        rows.extend(listed.cloned().map(PageRow::Field));
        let says_overwrite = entry.overwrite.own.or(entry.overwrite.inherited).is_some();
        if is_of_your_own_files(entry) || says_overwrite {
            rows.push(PageRow::Overwrite);
        }
        let needing = self.entries_needing(entry).into_iter();
        rows.extend(needing.map(|(id, name)| PageRow::NeededBy(id, name)));
        let is_local_file = path_of(entry).is_some_and(|path| path.is_file());
        rows.extend(is_local_file.then_some(PageRow::OpenInEditor));
        rows.extend(remove);

        rows
    }

    pub(crate) fn rows_of_page(&self, entry: &Entry) -> Vec<PageRow> {
        let mut rows = match entry.kind {
            EntryKind::Pack => self.pack_rows(entry),
            EntryKind::Target => self.target_rows(entry),
            _ if is_an_addon(entry) => self.addon_rows(entry),
            _ => node_rows(entry),
        };
        if self.can_be_moved_elsewhere(entry) {
            let is_remove = |row: &PageRow| matches!(row, PageRow::Remove);
            let above_remove = rows.iter().position(is_remove).unwrap_or(rows.len());
            rows.insert(above_remove, PageRow::Move);
        }

        rows
    }

    pub(crate) fn row_selected_on_opening(&self) -> usize {
        let past_the_source = |row: &PageRow| !matches!(row, PageRow::Source { .. });
        let rows = self.selectable_page_rows();

        rows.iter().position(past_the_source).unwrap_or_default()
    }

    pub(crate) fn selected_page_row(&self) -> Option<PageRow> {
        let selected = self.entry_page()?.selected;

        self.selectable_page_rows().into_iter().nth(selected)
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
