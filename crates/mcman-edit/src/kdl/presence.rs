use mcman_types::Side;

use crate::{kdl::KdlPack, Entry, EntryId, InsertionPoint};

impl KdlPack {
    pub fn projects_present(&self, place: &InsertionPoint, side: Side) -> Vec<String> {
        let holders = self.holders(place);
        let inherited = side_within(&holders);
        let own = match side {
            Side::Both => inherited,
            one_sided => one_sided,
        };
        let groups: Vec<&EntryId> = holders
            .iter()
            .filter(|holder| holder.is_a_group())
            .map(|holder| &holder.id)
            .collect();
        let mut found = Vec::new();
        present(
            &self.analysis.entries,
            Side::Both,
            &groups,
            [inherited, own],
            &mut found,
        );

        found
    }

    pub fn inherited_side(&self, place: &InsertionPoint) -> Side {
        side_within(&self.holders(place))
    }

    fn holders(&self, place: &InsertionPoint) -> Vec<&Entry> {
        let holder = match place {
            InsertionPoint::Into(id) => Some(id.clone()),
            InsertionPoint::Before(id) | InsertionPoint::After(id) => {
                let parent = id.0.rsplit_once('/');

                parent.map(|(parent, _)| EntryId(parent.to_owned()))
            }
            InsertionPoint::InFolder(_) => None,
        };

        holder
            .and_then(|id| Entry::lineage(&self.analysis.entries, &id))
            .unwrap_or_default()
    }
}

fn side_within(holders: &[&Entry]) -> Side {
    holders
        .iter()
        .rev()
        .find_map(|holder| holder.meta.side)
        .unwrap_or(Side::Both)
}

fn present(
    entries: &[Entry],
    side_above: Side,
    groups: &[&EntryId],
    sides: [Side; 2],
    found: &mut Vec<String>,
) {
    for entry in entries {
        let side = entry.meta.side.unwrap_or(side_above);
        if side == Side::Both || sides.contains(&side) {
            found.extend(entry.modrinth().map(|modrinth| modrinth.id.clone()));
        }
        if entry.is_a_directory() || groups.contains(&&entry.id) {
            present(&entry.children, side, groups, sides, found);
        }
    }
}
