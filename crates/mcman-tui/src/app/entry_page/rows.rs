use mcman_edit::{Entry, EntryId, EntryKind, Field, FieldKind};
use mcman_model::addons::AddonKind;
use mcman_ops::editing::{has_project_page, PackFile};

use crate::app::{disk_path as path_of, is_a_client_target, project_of, App};

const CHECKSUMS: [&str; 3] = ["sha1", "sha256", "sha512"];
const ADDON_FIELDS_SELDOM_SET: [&str; 4] = ["loader", "files", "classifier", "extension"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageRow {
    Problem(String),
    Version(&'static str),
    Side,
    Field(Field),
    Overwrite,
    Update(String),
    UpdateAll(usize),
    Play,
    Build,
    OpenInEditor,
    Move,
    Remove,
    Heading(String),
    Source { kind: AddonKind, has_page: bool },
    From(String),
    Info(&'static str, String),
    Listed(EntryId),
}

impl PageRow {
    pub(crate) fn is_selectable(&self, entry: &Entry) -> bool {
        match self {
            Self::Problem(_) | Self::Heading(_) | Self::Info(..) => false,
            Self::Source { has_page, .. } => *has_page,
            Self::From(_) => entry.kind != EntryKind::CopiedFolder,
            _ => true,
        }
    }

    pub(crate) fn is_a_button(&self) -> bool {
        matches!(
            self,
            Self::Update(_)
                | Self::UpdateAll(_)
                | Self::Play
                | Self::Build
                | Self::OpenInEditor
                | Self::Move
                | Self::Remove
        )
    }
}

#[derive(Default)]
struct PageParts {
    problems: Vec<PageRow>,
    fields: Vec<PageRow>,
    buttons: Vec<PageRow>,
    sections: Vec<PageRow>,
}

impl PageParts {
    fn section(&mut self, heading: impl Into<String>, rows: impl IntoIterator<Item = PageRow>) {
        let mut rows = rows.into_iter().peekable();
        if rows.peek().is_some() {
            self.sections.push(PageRow::Heading(heading.into()));
            self.sections.extend(rows);
        }
    }

    fn into_rows(self) -> Vec<PageRow> {
        [self.problems, self.fields, self.buttons, self.sections].concat()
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

fn where_it_comes_from(entry: &Entry) -> Option<PageRow> {
    if is_of_your_own_files(entry) {
        return (!entry.is_missing_its_name).then(|| PageRow::From(entry.name.clone()));
    }
    let kind = entry.addon_kind()?;
    let has_page = project_of(entry).is_some();

    Some(PageRow::Source { kind, has_page })
}

fn node_parts(entry: &Entry) -> PageParts {
    let is_unwritten_checksum =
        |field: &&Field| field.value.is_none() && CHECKSUMS.contains(&field.name.as_str());
    let fields = entry
        .fields
        .iter()
        .filter(|field| !is_unwritten_checksum(field))
        .cloned()
        .map(PageRow::Field);

    PageParts {
        problems: entry
            .problem
            .clone()
            .map(PageRow::Problem)
            .into_iter()
            .collect(),
        fields: fields.collect(),
        ..PageParts::default()
    }
}

impl App {
    fn target_parts(&self, target: &Entry) -> PageParts {
        let mut parts = node_parts(target);
        if self.document.builds_targets() {
            parts
                .buttons
                .extend(is_a_client_target(target).then_some(PageRow::Play));
            parts.buttons.push(PageRow::Build);
        }
        let reached = self.reached_by_target(&target.id);
        let heading = self.summary_of_what_it_gets(&reached);
        parts.sections.push(PageRow::Heading(heading));
        parts
            .sections
            .extend(reached.iter().cloned().map(PageRow::Listed));

        parts
    }

    fn pack_parts(&self, pack: &Entry) -> PageParts {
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
        let info = [
            PageRow::Info("format", format.to_owned()),
            PageRow::Info("path", self.file_path().display().to_string()),
        ];
        let updatable = self.updatable().len();
        let mut parts = PageParts {
            problems: self
                .problems
                .iter()
                .cloned()
                .map(PageRow::Problem)
                .collect(),
            fields: pack.fields.iter().cloned().map(PageRow::Field).collect(),
            buttons: (updatable > 0)
                .then_some(PageRow::UpdateAll(updatable))
                .into_iter()
                .collect(),
            ..PageParts::default()
        };
        parts.section("file", made_for.chain(info));

        parts
    }

    fn addon_parts(&self, entry: &Entry) -> PageParts {
        if let Some(problem) = &entry.problem {
            let mut parts = PageParts {
                problems: vec![PageRow::Problem(problem.clone())],
                ..PageParts::default()
            };
            parts.section("from", where_it_comes_from(entry));
            return parts;
        }
        let mut parts = PageParts::default();

        let nothing_matches = self.problem_of(entry).map(PageRow::Problem);
        parts.problems.extend(nothing_matches);
        parts
            .fields
            .extend(entry.version_field.map(PageRow::Version));
        parts
            .fields
            .extend(entry.actions.set_side.then_some(PageRow::Side));
        let listed = entry.fields.iter().filter(|field| is_listed(field));
        parts.fields.extend(listed.cloned().map(PageRow::Field));
        let says_overwrite = entry.overwrite.own.or(entry.overwrite.inherited).is_some();
        if is_of_your_own_files(entry) || says_overwrite {
            parts.fields.push(PageRow::Overwrite);
        }

        let newer = self.newer(entry).filter(|_| entry.actions.update);
        parts
            .buttons
            .extend(newer.map(|release| PageRow::Update(release.version_number)));
        let is_local_file = path_of(entry).is_some_and(|path| path.is_file());
        parts
            .buttons
            .extend(is_local_file.then_some(PageRow::OpenInEditor));

        parts.section("from", where_it_comes_from(entry));
        let needing = self.entries_needing(entry).into_iter();
        parts.section("needed by", needing.map(|(id, _)| PageRow::Listed(id)));

        parts
    }

    pub(crate) fn rows_of_page(&self, entry: &Entry) -> Vec<PageRow> {
        let mut parts = match entry.kind {
            EntryKind::Pack => self.pack_parts(entry),
            EntryKind::Target => self.target_parts(entry),
            _ if is_an_addon(entry) => self.addon_parts(entry),
            _ => node_parts(entry),
        };
        if self.can_be_moved_elsewhere(entry) {
            parts.buttons.push(PageRow::Move);
        }
        if entry.actions.remove {
            parts.buttons.push(PageRow::Remove);
        }

        parts.into_rows()
    }

    pub(crate) fn version_is_picked_from_a_list(&self, entry: &Entry) -> bool {
        project_of(entry).is_some_and(|(source, _)| has_project_page(source))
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
