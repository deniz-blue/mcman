use mcman_edit::{
    kdl::KdlPack, Edit, Entry, EntryId, FieldValue, Folder, InsertionPoint, NewAddon, PackDocument,
    ReleaseFile, Row, Setting,
};
use mcman_io::relative_path::RelativePath;
use mcman_types::Side;
use miette::{miette, IntoDiagnostic, Result, SourceSpan};

use crate::pull::change::NewUse;

#[derive(Default)]
pub struct ManifestLayout {
    targets: Vec<(String, Vec<EntryId>)>,
    folders: Vec<DirLine>,
}

struct DirLine {
    id: EntryId,
    groups: Vec<EntryId>,
    folder: String,
    side: Option<Side>,
}

impl ManifestLayout {
    pub fn of(pack: &KdlPack) -> Self {
        let mut layout = Self::default();
        layout.read(&pack.entries(), &mut Vec::new(), None);

        layout
    }

    fn read(&mut self, entries: &[Entry], groups: &mut Vec<EntryId>, side_above: Option<Side>) {
        for entry in entries {
            let side = entry.side.or(side_above);
            if matches!(entry.row, Row::Setting(Setting::Target, _)) {
                self.targets.push((entry.name.clone(), groups.clone()));
            } else if matches!(entry.row, Row::Folder(Folder::Directory, _)) {
                self.folders.push(DirLine {
                    id: entry.id.clone(),
                    groups: groups.clone(),
                    folder: entry.inner_folder(),
                    side,
                });
                self.read(&entry.children, groups, side);
            } else if entry.group_header().is_some() {
                groups.push(entry.id.clone());
                self.read(&entry.children, groups, side);
                groups.pop();
            }
        }
    }

    fn groups_of(&self, target: &str) -> &[EntryId] {
        self.targets
            .iter()
            .find(|(name, _)| name == target)
            .map_or(&[], |(_, groups)| groups)
    }

    fn dir_line(
        &self,
        target: &str,
        folder: &RelativePath,
        side: Option<Side>,
        target_side: Side,
    ) -> Option<&DirLine> {
        let folder = if folder.is_root() {
            String::new()
        } else {
            folder.to_string()
        };
        let groups = self.groups_of(target);

        self.folders
            .iter()
            .rev()
            .filter(|line| line.folder == folder && groups.starts_with(&line.groups))
            .filter(|line| line.side.is_none_or(|own| own.overlaps(target_side)))
            .filter(|line| line.side.is_none() || side.is_none() || line.side == side)
            .max_by_key(|line| (line.side == side, line.side.is_none(), line.groups.len()))
    }

    fn last_group_of(&self, target: &str) -> InsertionPoint {
        match self.groups_of(target).last() {
            Some(group) => InsertionPoint::Into(group.clone()),
            None => InsertionPoint::End,
        }
    }

    pub fn side_given_to(
        &self,
        pack: &KdlPack,
        target: &str,
        target_side: Side,
        new: &NewUse,
    ) -> Side {
        let place = match self.dir_line(target, &new.directory, new.side, target_side) {
            Some(line) => InsertionPoint::Into(line.id.clone()),
            None => self.last_group_of(target),
        };

        pack.inherited_side(&place)
    }

    pub fn targets_getting(
        &self,
        target: &str,
        folder: &RelativePath,
        side: Option<Side>,
        target_side: Side,
    ) -> Vec<String> {
        let groups = match self.dir_line(target, folder, side, target_side) {
            Some(line) => &line.groups[..],
            None => self.groups_of(target),
        };

        self.targets
            .iter()
            .filter(|(_, held)| held.starts_with(groups))
            .map(|(name, _)| name.clone())
            .collect()
    }
}

pub fn add_use(pack: &mut KdlPack, target: &str, target_side: Side, new: &NewUse) -> Result<()> {
    let layout = ManifestLayout::of(pack);

    let line = layout.dir_line(target, &new.directory, new.side, target_side);
    let place = match line {
        Some(line) => InsertionPoint::Into(line.id.clone()),
        None if new.directory.is_root() => layout.last_group_of(target),
        None => {
            let folder = FieldValue::Text(new.directory.to_string());
            let added = apply(
                pack,
                &Edit::AddNode {
                    place: layout.last_group_of(target),
                    node: "dir".to_owned(),
                    fields: vec![("folder".to_owned(), folder)],
                },
            )?;

            InsertionPoint::Into(added.ok_or_else(|| miette!("could not add a `dir`"))?)
        }
    };

    apply(pack, &add(place, new))?;

    Ok(())
}

pub fn remove_entry(pack: &mut KdlPack, span: SourceSpan) -> Result<()> {
    let id = entry_id(pack, span)?;
    apply(pack, &Edit::Remove { id })?;

    Ok(())
}

pub fn set_version(pack: &mut KdlPack, span: SourceSpan, release: &ReleaseFile) -> Result<()> {
    let entry = entry_at(pack, span)?;
    let release = release.clone();
    let edit = if entry.is_pinned() {
        Edit::SetVersion {
            id: entry.id,
            release,
        }
    } else {
        Edit::Pin {
            id: entry.id,
            release,
        }
    };
    apply(pack, &edit)?;

    Ok(())
}

pub fn replace_entry(pack: &mut KdlPack, span: SourceSpan, with: &NewUse) -> Result<()> {
    let id = entry_id(pack, span)?;

    pack.replace_source(&id, &with.source).into_diagnostic()
}

fn add(place: InsertionPoint, new: &NewUse) -> Edit {
    Edit::Add {
        place,
        addon: Box::new(NewAddon {
            title: mcman_edit::entry_name(&new.source),
            source: new.source.clone(),
            side: new.side,
            folder: "",
            version: None,
            download: None,
        }),
    }
}

fn apply(pack: &mut KdlPack, edit: &Edit) -> Result<Option<EntryId>> {
    pack.apply(edit).into_diagnostic()
}

fn entry_id(pack: &KdlPack, span: SourceSpan) -> Result<EntryId> {
    pack.entry_at(span.offset())
        .ok_or_else(|| miette!("the line to change is no longer in the manifest"))
}

fn entry_at(pack: &KdlPack, span: SourceSpan) -> Result<Entry> {
    let id = entry_id(pack, span)?;

    Entry::find(&pack.entries(), &id)
        .ok_or_else(|| miette!("the line to change is no longer in the manifest"))
}
