use mcman_types::Side;

use crate::{kdl::tree, Entry, EntryId, EntryKind, Place};

struct Reach {
    groups: Vec<EntryId>,
    side: Side,
}

struct Found<'a> {
    entry: &'a Entry,
    reach: Reach,
}

pub fn present_wherever(text: &str, place: &Place) -> Vec<String> {
    let entries = tree::entries(text, &Default::default());
    let mut found = Vec::new();
    walk(&entries, &[], &mut found);
    let new = reach_of(&found, place);

    found
        .iter()
        .filter(|existing| covers(&existing.reach, &new))
        .filter_map(|existing| existing.entry.modrinth.as_ref())
        .map(|modrinth| modrinth.project.clone())
        .collect()
}

fn walk<'a>(entries: &'a [Entry], groups: &[EntryId], found: &mut Vec<Found<'a>>) {
    for entry in entries {
        let reach = Reach {
            groups: groups.to_vec(),
            side: entry
                .sides
                .own
                .or(entry.sides.inherited)
                .unwrap_or_default(),
        };
        found.push(Found { entry, reach });

        match entry.kind {
            EntryKind::Group => {
                let inner: Vec<EntryId> = groups.iter().chain([&entry.id]).cloned().collect();
                walk(&entry.children, &inner, found);
            }
            EntryKind::Directory => walk(&entry.children, groups, found),
            _ => {}
        }
    }
}

fn reach_of(found: &[Found], place: &Place) -> Reach {
    let (id, into) = match place {
        Place::Into(id) => (id, true),
        Place::After(id) => (id, false),
        Place::End => {
            return Reach {
                groups: Vec::new(),
                side: Side::Both,
            }
        }
    };
    let Some(anchor) = found.iter().find(|found| found.entry.id == *id) else {
        return Reach {
            groups: Vec::new(),
            side: Side::Both,
        };
    };
    let mut groups = anchor.reach.groups.clone();

    if into && anchor.entry.kind == EntryKind::Group {
        groups.push(anchor.entry.id.clone());
    }
    let side = match into {
        true => anchor.reach.side,
        false => anchor.entry.sides.inherited.unwrap_or_default(),
    };

    Reach { groups, side }
}

fn covers(existing: &Reach, new: &Reach) -> bool {
    new.groups.starts_with(&existing.groups)
        && (existing.side == Side::Both || existing.side == new.side)
}
