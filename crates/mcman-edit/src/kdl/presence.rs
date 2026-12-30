use std::collections::BTreeMap;

use mcman_types::Side;

use crate::{kdl::tree, Entry, EntryId, EntryKind, InsertionPoint};

struct Reach {
    groups: Vec<EntryId>,
    side: Side,
}

struct Found<'a> {
    entry: &'a Entry,
    reach: Reach,
}

pub fn projects_present(text: &str, place: &InsertionPoint, side: Side) -> Vec<String> {
    let entries = tree::entries(text, &BTreeMap::default());
    let mut found = Vec::new();
    walk(&entries, &[], &mut found);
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
        .filter_map(|existing| existing.entry.modrinth.as_ref())
        .map(|modrinth| modrinth.project.clone())
        .collect()
}

pub fn inherited_side(text: &str, place: &InsertionPoint) -> Side {
    let entries = tree::entries(text, &BTreeMap::default());
    let mut found = Vec::new();
    walk(&entries, &[], &mut found);

    reach_of(&found, place).side
}

fn walk<'a>(entries: &'a [Entry], groups: &[EntryId], found: &mut Vec<Found<'a>>) {
    for entry in entries {
        let reach = Reach {
            groups: groups.to_vec(),
            side: entry.side.own.or(entry.side.inherited).unwrap_or_default(),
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

    if into && anchor.entry.kind == EntryKind::Group {
        groups.push(anchor.entry.id.clone());
    }
    let side = if into {
        anchor.reach.side
    } else {
        anchor.entry.side.inherited.unwrap_or_default()
    };

    Reach { groups, side }
}

fn covers(existing: &Reach, new: &Reach) -> bool {
    new.groups.starts_with(&existing.groups)
        && (existing.side == Side::Both || existing.side == new.side)
}
