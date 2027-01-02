use mcman_model::{addons::AddonKind, manifest::Line};
use mcman_types::Side;

use crate::{Entry, EntryId, InsertionPoint, Item};

impl InsertionPoint {
    pub fn for_new_addon(
        entries: &[Entry],
        anchor: Option<&Entry>,
        folder: &'static str,
        source: AddonKind,
    ) -> Self {
        match source {
            AddonKind::PaperMc | AddonKind::Fabric | AddonKind::NeoForge | AddonKind::Forge => {
                Self::InFolder(folder)
            }
            AddonKind::File | AddonKind::Folder => Self::beside(anchor, folder),
            AddonKind::Modrinth
            | AddonKind::CurseForge
            | AddonKind::Hangar
            | AddonKind::Spigot
            | AddonKind::GitHub
            | AddonKind::Maven
            | AddonKind::Jenkins
            | AddonKind::BuildTools
            | AddonKind::Git
            | AddonKind::Download => Self::in_folder_near(entries, anchor, folder),
        }
    }

    pub fn holders<'a>(&self, entries: &'a [Entry]) -> Vec<&'a Entry> {
        match self {
            Self::Into(id) => Entry::lineage(entries, id).unwrap_or_default(),
            Self::Before(id) | Self::After(id) => {
                let mut above = Entry::lineage(entries, id).unwrap_or_default();
                above.pop();

                above
            }
            Self::InFolder("") => Vec::new(),
            Self::InFolder(folder) => {
                let directories = Entry::directories_installing_to(entries, folder);
                let found = directories.iter().find(|entry| {
                    let side = Entry::effective_side(entries, &entry.id);

                    matches!(side, None | Some(Side::Both))
                });

                found
                    .and_then(|entry| Entry::lineage(entries, &entry.id))
                    .unwrap_or_default()
            }
        }
    }

    fn beside(anchor: Option<&Entry>, folder: &'static str) -> Self {
        match anchor {
            None => Self::InFolder(folder),
            Some(entry) if entry.is_a_directory_or_group() => Self::Into(entry.id.clone()),
            Some(entry) => Self::After(entry.id.clone()),
        }
    }

    fn in_folder_near(entries: &[Entry], anchor: Option<&Entry>, folder: &'static str) -> Self {
        let lineage = anchor
            .and_then(|entry| Entry::lineage(entries, &entry.id))
            .unwrap_or_default();
        let inside = anchor.map(Entry::inner_folder).unwrap_or_default();
        let in_package = lineage
            .iter()
            .rev()
            .skip(1)
            .any(|entry| matches!(entry.item, Item::Line(Line::Package(_))));
        let already_in = inside.split('/').any(|segment| segment == folder);

        match anchor {
            Some(entry) if already_in && !in_package => {
                if entry.is_a_directory_or_group() {
                    Self::Into(entry.id.clone())
                } else {
                    Self::After(entry.id.clone())
                }
            }
            None | Some(_) => match directory_nearby(&lineage, folder) {
                Some(id) => Self::Into(id),
                None => Self::InFolder(folder),
            },
        }
    }
}

fn directory_nearby(lineage: &[&Entry], folder: &str) -> Option<EntryId> {
    let is_section = |entry: &&&Entry| {
        entry.is_a_group() || entry.is_a_directory() && entry.inner_folder() == entry.folder
    };

    lineage.iter().rev().filter(is_section).find_map(|section| {
        let directories = Entry::directories_installing_to(&section.children, folder);

        directories.first().map(|directory| directory.id.clone())
    })
}
