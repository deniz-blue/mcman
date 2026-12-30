use std::ptr;

use crate::check::{
    evaluate::{
        dependencies::UnmetDependencies,
        loaded_mods::{LoadedMod, LoadedMods},
        Findings, TargetJar,
    },
    finding::{Fix, Problem, Severity},
    metadata::Relation,
};

pub(super) struct MissingMod<'a> {
    needed_by: Vec<String>,
    versions: Option<String>,
    jars: Vec<&'a TargetJar>,
}

impl<'a> UnmetDependencies<'a> {
    pub(super) fn note_missing(&mut self, loaded: LoadedMod<'a>, relation: &Relation) {
        let ids: Vec<&str> = relation
            .any_of
            .iter()
            .map(|wanted| wanted.id.as_str())
            .collect();
        let versions = match relation.any_of.as_slice() {
            [wanted] if !wanted.versions.accepts_anything() => Some(wanted.versions.to_string()),
            _ => None,
        };
        let needed_by = &loaded.metadata.name;
        let needed = self
            .missing
            .entry(ids.join(" or "))
            .or_insert_with(|| MissingMod {
                needed_by: Vec::new(),
                versions: versions.clone(),
                jars: Vec::new(),
            });
        if !needed.jars.iter().any(|jar| ptr::eq(*jar, loaded.jar)) {
            needed.jars.push(loaded.jar);
        }
        if !needed.needed_by.contains(needed_by) {
            needed.needed_by.push(needed_by.clone());
            if needed.versions != versions {
                needed.versions = None;
            }
        }
    }

    pub fn report_missing(self, mods: &LoadedMods<'a>, findings: &mut Findings) {
        for (id, needed) in self.missing {
            let fix = mods.in_another_format(&id);
            let problem = Problem::MissingDependency {
                id,
                needed_by: needed.needed_by,
                versions: needed.versions,
            };

            findings.report(Severity::Error, problem, fix, &needed.jars);
        }
    }
}

impl LoadedMods<'_> {
    fn in_another_format(&self, id: &str) -> Option<Fix> {
        let wanted = self.key(id);

        self.jars.iter().find_map(|installed| {
            let (file, _) =
                installed.jar.declared.iter().find(|(_, mods)| {
                    mods.iter().any(|metadata| self.key(&metadata.id) == wanted)
                })?;
            let is_read = self
                .runtime
                .loader
                .metadata_files(self.runtime.game.as_deref())
                .contains(file);

            (!is_read).then(|| Fix::ThereForAnotherLoader {
                file: installed.file.clone(),
                made_for: file.made_for(),
            })
        })
    }
}
