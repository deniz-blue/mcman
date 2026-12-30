use std::collections::BTreeMap;

use mcman_kdl::DecodeError;
use mcman_model::{
    flat::{self, FlatManifest},
    manifest::{Manifest, ReadManifest},
};
use miette::Diagnostic;

use crate::{kdl::tree, Entry};

#[derive(Clone)]
pub struct Analysis {
    pub read: ReadManifest,
    pub flat: FlatManifest,
    pub problems: Vec<DecodeError>,
    pub entries: Vec<Entry>,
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

        Self {
            read,
            flat,
            problems,
            entries,
        }
    }
}
