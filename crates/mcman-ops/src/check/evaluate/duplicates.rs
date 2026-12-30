use std::{collections::BTreeMap, ptr};

use crate::check::{
    evaluate::{
        loaded_mods::{latest_first, LoadedMod, LoadedMods},
        Findings, TargetJar,
    },
    finding::{Problem, Severity},
    loader::{JarLoader, SecondCopy},
};

type CopiesById<'a> = BTreeMap<&'a str, Vec<LoadedMod<'a>>>;

#[derive(Default)]
struct TopLevelCopies<'a> {
    own: CopiesById<'a>,
    provided: CopiesById<'a>,
}

struct RepeatedMod<'a> {
    id: &'a str,
    copies: Vec<LoadedMod<'a>>,
    second_copy: SecondCopy,
}

impl<'a> LoadedMods<'a> {
    pub(super) fn check_duplicates(&self, findings: &mut Findings) {
        let copies = self.top_level_copies();
        let mut repeated = self.installed_twice(&copies);
        repeated.extend(self.provided_twice(&copies));

        for found in repeated {
            found.report(findings);
        }
    }

    fn top_level_copies(&self) -> TopLevelCopies<'a> {
        let loader = self.runtime.loader;
        let mut copies = TopLevelCopies::default();

        for loaded in self.mods.iter().filter(|loaded| loaded.is_top_level) {
            let own: &mut Vec<LoadedMod<'a>> = copies.own.entry(&loaded.metadata.id).or_default();
            if own.iter().all(|held| !ptr::eq(held.jar, loaded.jar)) {
                own.push(*loaded);
            }
            if matches!(loader, JarLoader::Fabric | JarLoader::Quilt) {
                for alias in &loaded.metadata.provides {
                    copies.provided.entry(&alias.id).or_default().push(*loaded);
                }
            }
        }

        copies
    }

    fn installed_twice(&self, top_level: &TopLevelCopies<'a>) -> Vec<RepeatedMod<'a>> {
        let repeated = top_level.own.iter().filter(|(_, copies)| copies.len() > 1);

        repeated
            .map(|(id, copies)| {
                let is_second_entry = copies.iter().any(|copy| {
                    self.mods
                        .iter()
                        .find(|loaded| ptr::eq(loaded.jar, copy.jar) && loaded.is_top_level)
                        .is_some_and(|first| first.metadata.id != *id)
                });
                let second_copy = if is_second_entry {
                    SecondCopy::Refused
                } else {
                    self.runtime.loader.second_copy()
                };

                RepeatedMod {
                    id,
                    copies: copies.clone(),
                    second_copy,
                }
            })
            .collect()
    }

    fn provided_twice(&self, top_level: &TopLevelCopies<'a>) -> Vec<RepeatedMod<'a>> {
        let mut repeated = Vec::new();

        for (id, providers) in &top_level.provided {
            let mut copies = top_level.own.get(id).cloned().unwrap_or_default();
            let owners = copies.len();
            for provider in providers {
                if copies.iter().all(|held| !ptr::eq(held.jar, provider.jar)) {
                    copies.push(*provider);
                }
            }
            if copies.len() < 2 || copies.len() == owners {
                continue;
            }
            let mut provider_ids: Vec<&str> = providers
                .iter()
                .map(|provider| provider.metadata.id.as_str())
                .filter(|provider| provider != id)
                .collect();
            provider_ids.sort_unstable();
            provider_ids.dedup();
            let second_copy = match self.runtime.loader {
                JarLoader::Quilt => SecondCopy::Refused,
                _ if provider_ids.len() > 1 => SecondCopy::Refused,
                _ => SecondCopy::OneIgnored,
            };
            repeated.push(RepeatedMod {
                id,
                copies,
                second_copy,
            });
        }

        repeated
    }
}

impl RepeatedMod<'_> {
    fn report(mut self, findings: &mut Findings) {
        self.copies
            .sort_by(|left, right| latest_first(&left.metadata.version, &right.metadata.version));
        let jars: Vec<&TargetJar> = self.copies.iter().map(|copy| copy.jar).collect();
        let problem = Problem::SameModTwice {
            id: self.id.to_owned(),
            files: jars.iter().map(|jar| jar.file.clone()).collect(),
            loads: (self.second_copy == SecondCopy::OlderIgnored).then(|| jars[0].file.clone()),
            is_refused: self.second_copy == SecondCopy::Refused,
        };
        let severity = match self.second_copy {
            SecondCopy::Refused => Severity::Error,
            SecondCopy::OlderIgnored | SecondCopy::OneIgnored => Severity::Warning,
        };

        findings.report(severity, problem, None, &jars);
    }
}
