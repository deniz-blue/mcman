use std::ptr;

use mcman_jar::DependencyKind;

use crate::{
    evaluate::{
        loaded_mods::{LoadedMod, LoadedMods},
        Findings, TargetJar,
    },
    finding::{Problem, Severity},
    metadata::{ModRequirement, Relation},
};

struct Clash {
    with: String,
    version: String,
}

impl<'a> LoadedMods<'a> {
    pub(super) fn check_conflict(
        &self,
        loaded: LoadedMod<'a>,
        relation: &Relation,
        findings: &mut Findings,
    ) {
        for wanted in &relation.any_of {
            let is_itself = wanted.id == loaded.metadata.id
                || loaded
                    .metadata
                    .provides
                    .iter()
                    .any(|alias| alias.id == wanted.id);
            if is_itself {
                continue;
            }
            let Some(Clash { with, version }) = self.clash_with(wanted) else {
                continue;
            };
            let declared_by = loaded.metadata.name.clone();
            let (severity, problem) = match relation.kind {
                DependencyKind::Incompatible => (
                    Severity::Error,
                    Problem::Incompatible {
                        declared_by,
                        with,
                        version,
                    },
                ),
                DependencyKind::Required
                | DependencyKind::Optional
                | DependencyKind::Discouraged
                | DependencyKind::Suggested => (
                    Severity::Warning,
                    Problem::Conflicting {
                        declared_by,
                        with,
                        version,
                    },
                ),
            };

            findings.report(severity, problem, None, &[loaded.jar]);
        }
    }

    fn clash_with(&self, wanted: &ModRequirement) -> Option<Clash> {
        if wanted.id == "minecraft" {
            let game = self
                .game_release()
                .filter(|game| wanted.versions.accepts(game))?;

            return Some(Clash {
                with: "Minecraft".to_owned(),
                version: game.to_owned(),
            });
        }
        let copies = self.present.get(&self.key(&wanted.id))?;
        let all_match = copies
            .iter()
            .all(|copy| wanted.versions.accepts(copy.version));
        let latest = copies.first().filter(|_| all_match)?;

        Some(Clash {
            with: self.name_of(&wanted.id, latest.jar),
            version: latest.version.to_owned(),
        })
    }

    fn name_of(&self, id: &str, jar: &TargetJar) -> String {
        self.mods
            .iter()
            .find(|loaded| {
                ptr::eq(loaded.jar, jar) && self.key(&loaded.metadata.id) == self.key(id)
            })
            .map_or_else(|| id.to_owned(), |loaded| loaded.metadata.name.clone())
    }
}
