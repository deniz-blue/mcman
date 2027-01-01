use std::{collections::BTreeMap, path::PathBuf};

use kdl::KdlNode;
use mcman_kdl::{DecodeError, KdlNamedNode, KdlWrite};
use mcman_model::{
    addons::{Addon, AddonKind, AddonMeta, AddonSource},
    manifest::{Line, Package, TargetMeta},
};
use mcman_types::Side;

use crate::{
    introduced_problems, kdl::analysis::Analysis, replay::replayed, Actions, Edit, EditError,
    Entry, EntryField, EntryId, FileContents, FileRewrite, Item, ListedIn, PackDocument,
    PackHeader,
};

mod analysis;
mod apply;
mod describe;
mod draft;
mod field_edit;
mod fields;
mod header;
mod line;
mod nodes;
mod presence;
mod reach;
mod tree;

pub use describe::blank_fields;

pub fn use_line(source: &AddonSource, side: Option<Side>) -> String {
    use_node(source, side).to_string().trim().to_owned()
}

fn use_node(source: &AddonSource, side: Option<Side>) -> KdlNode {
    let mut node = source.to_kdl(Addon::NODE_NAME);
    let meta = AddonMeta {
        side,
        ..AddonMeta::default()
    };
    meta.write(&mut node);

    node
}

pub fn actions(entry: &Entry) -> Actions {
    if matches!(entry.item, Item::Pack | Item::OnDisk) {
        return Actions::default();
    }
    let is_free = !entry
        .addon_item()
        .is_some_and(|addon| addon.listed_in == ListedIn::Package);
    let is_pinned_by_hand = matches!(
        entry.addon_kind(),
        Some(AddonKind::CurseForge | AddonKind::Hangar | AddonKind::Spigot | AddonKind::GitHub)
    );
    let version_entry = entry.addon().and_then(AddonSource::version_entry);

    Actions {
        remove: true,
        relocate: true,
        set_side: takes_a_side(entry),
        update: is_free && entry.modrinth().is_some(),
        pin: is_free && is_pinned_by_hand,
        version_field: version_entry.map(|version| version.name),
    }
}

fn takes_a_side(entry: &Entry) -> bool {
    let names_a_source = entry
        .addon_item()
        .is_some_and(|addon| addon.listed_in != ListedIn::Pack);

    !names_a_source
        && describe::of_row(entry).is_some_and(|description| {
            description
                .entries
                .iter()
                .any(|taken| taken.entry.name == AddonMeta::SIDE_PROPERTY)
        })
}

#[derive(Clone)]
pub struct KdlPack {
    pub path: PathBuf,
    name: String,
    original: String,
    text: String,
    analysis: Analysis,
    updated: BTreeMap<String, String>,
}

impl KdlPack {
    pub fn new(path: PathBuf, name: String, text: String) -> Self {
        let updated = BTreeMap::new();

        Self {
            path,
            name,
            original: text.clone(),
            analysis: Analysis::of(&text, &updated),
            text,
            updated,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn entry_at(&self, byte_offset: usize) -> Option<EntryId> {
        let document = &self.analysis.read.document;
        let path = nodes::path_at(document, byte_offset);
        let root = &document.nodes()[*path.first()?];

        (root.name().value() != TargetMeta::NODE_NAME).then(|| nodes::id_of(&path))
    }

    pub fn pack_entry(&self) -> Entry {
        let meta = &self.analysis.read.manifest.root.meta;
        let name = meta.pack_name(&self.name).to_owned();
        let mut entry = Entry::new(EntryId::of_the_pack(), name, Item::Pack);
        entry.version = meta.get("version").cloned();

        entry
    }

    pub fn takes(&self, entry: &Entry) -> Vec<&'static str> {
        let has_its_source = matches!(entry.item, Item::Line(Line::Include(_)));
        let is_in_a_package = Entry::lineage(&self.analysis.entries, &entry.id)
            .into_iter()
            .flatten()
            .any(|held| matches!(held.item, Item::Line(Line::Package(_))));
        let taken = describe::of_row(entry)
            .into_iter()
            .flat_map(|description| &description.children);

        taken
            .map(|child| child.name)
            .filter(|child| !(has_its_source && *child == Addon::NODE_NAME))
            .filter(|child| !(is_in_a_package && *child == Package::NODE_NAME))
            .collect()
    }

    pub fn problems(&self) -> Vec<DecodeError> {
        self.analysis.problems.clone()
    }

    pub fn line_of(&self, problem: &DecodeError) -> usize {
        let before = &self.text[..self.text.floor_char_boundary(problem.at.offset())];

        before.matches('\n').count() + 1
    }

    pub fn entries_to_resolve_again(&self) -> Vec<String> {
        self.updated
            .keys()
            .filter(|name| tree::has_project(&self.analysis.entries, name))
            .cloned()
            .collect()
    }

    fn keep(&mut self, analysis: Analysis, text: String, updated: BTreeMap<String, String>) {
        self.analysis = analysis;
        self.text = text;
        self.updated = updated;
    }

    fn set_text(&mut self, text: String, updated: BTreeMap<String, String>) {
        self.keep(Analysis::of(&text, &updated), text, updated);
    }

    fn set_checked_text(
        &mut self,
        text: String,
        updated: BTreeMap<String, String>,
    ) -> Result<(), EditError> {
        let analysis = Analysis::of(&text, &updated);
        let introduced =
            introduced_problems(self.analysis.problems.clone(), analysis.problems.clone());
        if !introduced.is_empty() {
            let messages: Vec<String> = introduced
                .into_iter()
                .map(|problem| problem.message)
                .collect();

            return Err(EditError::Invalid(messages.join("; ")));
        }
        self.keep(analysis, text, updated);

        Ok(())
    }
}

impl PackDocument for KdlPack {
    fn header(&self) -> PackHeader {
        header::header(&self.analysis.read.manifest.root, &self.name)
    }

    fn manifest(&self) -> Option<&KdlPack> {
        Some(self)
    }

    fn entries(&self) -> Vec<Entry> {
        self.analysis.entries.clone()
    }

    fn actions(&self, entry: &Entry) -> Actions {
        actions(entry)
    }

    fn fields(&self, id: &EntryId) -> Vec<EntryField> {
        tree::fields(&self.analysis.read.document, id)
    }

    fn details(&self, id: &EntryId) -> Vec<(&'static str, String)> {
        tree::details(&self.analysis.read.document, id)
    }

    fn side_choices(&self) -> &'static [Option<Side>] {
        &[
            None,
            Some(Side::Client),
            Some(Side::Server),
            Some(Side::Both),
        ]
    }

    fn apply(&mut self, edit: &Edit) -> Result<Option<EntryId>, EditError> {
        apply::apply(self, edit)
    }

    fn changes(&self) -> Vec<FileRewrite> {
        if self.text == self.original {
            return Vec::new();
        }

        vec![FileRewrite {
            path: self.path.clone(),
            before: Some(self.original.clone().into()),
            after: Some(self.text.clone().into()),
        }]
    }

    fn replay(&mut self, changes: &[FileRewrite]) -> Result<(), EditError> {
        for change in changes {
            if change.path != self.path {
                continue;
            }
            let on_disk = FileContents::from(self.text.clone());
            let replayed = replayed(change, Some(&on_disk))?;
            let text = replayed
                .as_ref()
                .and_then(FileContents::text)
                .unwrap_or_default()
                .to_owned();
            self.set_checked_text(text, self.updated.clone())?;
        }

        Ok(())
    }
}
