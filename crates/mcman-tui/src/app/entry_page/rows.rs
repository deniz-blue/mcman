use mcman_edit::{Entry, EntryField, EntryId, FieldKind, Item, Listing};
use mcman_editing::project_page::has_project_page;
use mcman_model::addons::AddonKind;
use mcman_model::manifest::Line;

use crate::app::{
    disk_path as path_of, entry_page::reached::summary_of_what_it_gets, is_a_client_target,
    pack::KnownPack, pages::DestinationPage, project_of,
};

const CHECKSUMS: [&str; 3] = ["sha1", "sha256", "sha512"];
const ADDON_FIELDS_SELDOM_SET: [&str; 4] = ["loader", "files", "classifier", "extension"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageRow {
    Problem(String),
    Version(&'static str),
    Side,
    Field(EntryField),
    Overwrite,
    Update(String),
    UpdateAll(usize),
    SaveAs,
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
            Self::From(_) => !entry.is_copied_folder(),
            _ => true,
        }
    }

    pub(crate) fn is_a_button(&self) -> bool {
        matches!(
            self,
            Self::Update(_)
                | Self::UpdateAll(_)
                | Self::SaveAs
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

fn is_listed(field: &EntryField) -> bool {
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

fn where_it_comes_from(entry: &Entry) -> Option<PageRow> {
    if is_of_your_own_files(entry) {
        let is_unnamed = entry
            .addon_item()
            .is_some_and(|addon| matches!(addon.listing, Listing::Unnamed(_)));

        return (!is_unnamed).then(|| PageRow::From(entry.name.clone()));
    }
    let kind = entry.addon_kind()?;
    let has_page = project_of(entry).is_some();

    Some(PageRow::Source { kind, has_page })
}

impl PageRow {
    pub(crate) fn all_of(pack: &KnownPack, entry: &Entry) -> Vec<Self> {
        let mut parts = match entry.item {
            Item::Pack => PageParts::of_the_pack(pack, entry),
            Item::Line(Line::Target(_)) => PageParts::of_target(pack, entry),
            Item::Addon(_) | Item::File => PageParts::of_addon(pack, entry),
            Item::Line(_) | Item::Select(_) | Item::Folder | Item::OnDisk | Item::AsWritten(_) => {
                PageParts::of_node(pack, entry)
            }
        };
        if DestinationPage::can_move(pack, entry) {
            parts.buttons.push(Self::Move);
        }
        if pack.document.actions(entry).remove {
            parts.buttons.push(Self::Remove);
        }

        parts.into_rows()
    }

    pub(crate) fn selectable_of(pack: &KnownPack, entry: &Entry) -> Vec<Self> {
        let mut rows = Self::all_of(pack, entry);
        rows.retain(|row| row.is_selectable(entry));

        rows
    }
}

impl PageParts {
    fn of_node(pack: &KnownPack, entry: &Entry) -> Self {
        let is_unwritten_checksum =
            |field: &EntryField| field.value.is_none() && CHECKSUMS.contains(&field.name.as_str());
        let fields = pack
            .document
            .fields(&entry.id)
            .into_iter()
            .filter(|field| !is_unwritten_checksum(field))
            .map(PageRow::Field);

        Self {
            problems: entry
                .problem
                .clone()
                .map(PageRow::Problem)
                .into_iter()
                .collect(),
            fields: fields.collect(),
            ..Self::default()
        }
    }

    fn of_target(pack: &KnownPack, target: &Entry) -> Self {
        let mut parts = Self::of_node(pack, target);
        if pack.document.manifest().is_some() {
            parts
                .buttons
                .extend(is_a_client_target(target).then_some(PageRow::Play));
            parts.buttons.push(PageRow::Build);
        }
        let reached = pack.reached_by_target(&target.id);
        let heading = summary_of_what_it_gets(&pack.entries, &reached);
        parts.sections.push(PageRow::Heading(heading));
        parts
            .sections
            .extend(reached.iter().cloned().map(PageRow::Listed));

        parts
    }

    fn of_the_pack(pack: &KnownPack, top: &Entry) -> Self {
        let made_for = pack
            .details_of(top)
            .into_iter()
            .map(|(label, value)| PageRow::Info(label, value));
        let info = [
            PageRow::Info("format", pack.file.format_name().to_owned()),
            PageRow::Info("path", pack.file_path().display().to_string()),
        ];
        let updatable = pack.updatable().len();
        let mut parts = Self {
            problems: pack
                .problems
                .iter()
                .cloned()
                .map(PageRow::Problem)
                .collect(),
            fields: pack
                .document
                .fields(&top.id)
                .into_iter()
                .map(PageRow::Field)
                .collect(),
            buttons: (updatable > 0)
                .then_some(PageRow::UpdateAll(updatable))
                .into_iter()
                .chain((!pack.file.is_an_instance()).then_some(PageRow::SaveAs))
                .collect(),
            ..Self::default()
        };
        parts.section("file", made_for.chain(info));

        parts
    }

    fn of_addon(pack: &KnownPack, entry: &Entry) -> Self {
        if let Some(problem) = &entry.problem {
            let mut parts = Self {
                problems: vec![PageRow::Problem(problem.clone())],
                ..Self::default()
            };
            parts.section("from", where_it_comes_from(entry));
            return parts;
        }
        let mut parts = Self::default();

        let nothing_matches = pack.looked_up.problem_of(entry).map(PageRow::Problem);
        parts.problems.extend(nothing_matches);
        let actions = pack.document.actions(entry);
        parts
            .fields
            .extend(actions.version_field.map(PageRow::Version));
        parts
            .fields
            .extend(actions.set_side.then_some(PageRow::Side));
        let listed = pack
            .document
            .fields(&entry.id)
            .into_iter()
            .filter(is_listed);
        parts.fields.extend(listed.map(PageRow::Field));
        let says_overwrite = Entry::effective_overwrite(&pack.entries, &entry.id).is_some();
        if is_of_your_own_files(entry) || says_overwrite {
            parts.fields.push(PageRow::Overwrite);
        }

        let newer = pack.looked_up.newer(entry).filter(|_| actions.update);
        parts
            .buttons
            .extend(newer.map(|release| PageRow::Update(release.version_number)));
        let is_local_file = path_of(entry).is_some_and(|path| path.is_file());
        parts
            .buttons
            .extend(is_local_file.then_some(PageRow::OpenInEditor));

        parts.section("from", where_it_comes_from(entry));
        let needing = pack
            .looked_up
            .entries_needing(&pack.entries, entry)
            .into_iter();
        parts.section("needed by", needing.map(|(id, _)| PageRow::Listed(id)));

        parts
    }
}

pub(crate) fn version_is_picked_from_a_list(entry: &Entry) -> bool {
    project_of(entry).is_some_and(|(source, _)| has_project_page(source))
}
