use std::collections::{BTreeSet, HashMap, HashSet};

pub(super) struct Batch<Found> {
    wanted: BTreeSet<String>,
    found: HashMap<String, Found>,
    missing: HashSet<String>,
}

impl<Found> Default for Batch<Found> {
    fn default() -> Self {
        Self {
            wanted: BTreeSet::new(),
            found: HashMap::new(),
            missing: HashSet::new(),
        }
    }
}

impl<Found: Clone> Batch<Found> {
    pub fn want(&mut self, names: impl IntoIterator<Item = String>) {
        self.wanted.extend(names);
    }

    pub fn unasked(&self) -> Vec<String> {
        self.wanted
            .iter()
            .filter(|name| !self.found.contains_key(*name) && !self.missing.contains(*name))
            .cloned()
            .collect()
    }

    pub fn answer<const NAMES: usize>(
        &mut self,
        fetched: Vec<Found>,
        names_of: impl Fn(&Found) -> [String; NAMES],
    ) {
        for found in fetched {
            for name in names_of(&found) {
                self.found.insert(name, found.clone());
            }
        }
        let asked = std::mem::take(&mut self.wanted);
        self.missing.extend(
            asked
                .into_iter()
                .filter(|name| !self.found.contains_key(name)),
        );
    }

    pub fn get(&self, name: &str) -> Option<Found> {
        self.found.get(name).cloned()
    }
}
