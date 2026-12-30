use std::collections::{BTreeMap, HashMap};

use kdl::KdlNode;
use mcman_kdl::DecodeError;
use mcman_model::{
    flat::{self, FlatManifest},
    manifest::{Manifest, ReadManifest},
};
use miette::Diagnostic;

use crate::{
    kdl::{nodes, tree},
    Entry, EntryId,
};

#[derive(Clone)]
pub struct Analysis {
    pub read: ReadManifest,
    pub flat: FlatManifest,
    pub problems: Vec<DecodeError>,
    pub entries: Vec<Entry>,
    pub ids_by_start: HashMap<usize, EntryId>,
}

impl Analysis {
    pub fn of(text: &str, updated: &BTreeMap<String, String>) -> Self {
        let read = Manifest::read_text(text);
        let (flat, unflattened) = flat::from_manifest_collecting(&read.manifest);
        let unflattened = unflattened.into_iter().map(|error| {
            let label = error.labels().and_then(|mut labels| labels.next());

            DecodeError {
                at: (label.map_or(0, |label| label.offset()), 0).into(),
                message: error.to_string(),
            }
        });
        let problems: Vec<DecodeError> = read.errors.iter().cloned().chain(unflattened).collect();
        let entries = tree::entries(&read, updated, &problems);
        let mut ids_by_start = HashMap::new();
        map_starts(read.document.nodes(), &mut Vec::new(), &mut ids_by_start);

        Self {
            read,
            flat,
            problems,
            entries,
            ids_by_start,
        }
    }
}

pub fn map_starts(lines: &[KdlNode], above: &mut Vec<usize>, found: &mut HashMap<usize, EntryId>) {
    for (index, line) in lines.iter().enumerate() {
        above.push(index);
        found.insert(nodes::start(line), nodes::id_of(above));
        map_starts(nodes::children(line), above, found);
        above.pop();
    }
}
