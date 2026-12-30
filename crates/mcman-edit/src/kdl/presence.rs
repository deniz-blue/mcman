use std::collections::BTreeMap;

use mcman_types::Side;

use crate::{kdl::tree, Entry, EntryId, Folder, InsertionPoint, Row};

struct Reach {
    groups: Vec<EntryId>,
    side: Side,
}

struct Found<'a> {
    entry: &'a Entry,
    reach: Reach,
    side_above: Side,
}

pub fn projects_present(text: &str, place: &InsertionPoint, side: Side) -> Vec<String> {
    let entries = tree::entries(text, &BTreeMap::default());
    let mut found = Vec::new();
    walk(&entries, &[], Side::Both, &mut found);
    let inherited = reach_of(&found, place);
    let own = Reach {
        groups: inherited.groups.clone(),
        side: match side {
            Side::Both => inherited.side,
            one_sided => one_sided,
        },
    };

    found
        .iter()
        .filter(|existing| covers(&existing.reach, &inherited) || covers(&existing.reach, &own))
        .filter_map(|existing| existing.entry.modrinth())
        .map(|modrinth| modrinth.id.clone())
        .collect()
}

pub fn inherited_side(text: &str, place: &InsertionPoint) -> Side {
    let entries = tree::entries(text, &BTreeMap::default());
    let mut found = Vec::new();
    walk(&entries, &[], Side::Both, &mut found);

    reach_of(&found, place).side
}

fn walk<'a>(
    entries: &'a [Entry],
    groups: &[EntryId],
    side_above: Side,
    found: &mut Vec<Found<'a>>,
) {
    for entry in entries {
        let side = entry.side.unwrap_or(side_above);
        found.push(Found {
            entry,
            reach: Reach {
                groups: groups.to_vec(),
                side,
            },
            side_above,
        });

        if entry.group_header().is_some() {
            let inner: Vec<EntryId> = groups.iter().chain([&entry.id]).cloned().collect();
            walk(&entry.children, &inner, side, found);
        } else if matches!(entry.row, Row::Folder(Folder::Directory, _)) {
            walk(&entry.children, groups, side, found);
        }
    }
}

fn reach_of(found: &[Found], place: &InsertionPoint) -> Reach {
    let (anchor, into) = match place {
        InsertionPoint::Into(id) => (found.iter().find(|found| found.entry.id == *id), true),
        InsertionPoint::Before(id) | InsertionPoint::After(id) => {
            (found.iter().find(|found| found.entry.id == *id), false)
        }
        InsertionPoint::End => (None, false),
    };
    let Some(anchor) = anchor else {
        return Reach {
            groups: Vec::new(),
            side: Side::Both,
        };
    };
    let mut groups = anchor.reach.groups.clone();

    if into && anchor.entry.group_header().is_some() {
        groups.push(anchor.entry.id.clone());
    }
    let side = if into {
        anchor.reach.side
    } else {
        anchor.side_above
    };

    Reach { groups, side }
}

fn covers(existing: &Reach, new: &Reach) -> bool {
    new.groups.starts_with(&existing.groups)
        && (existing.side == Side::Both || existing.side == new.side)
}
