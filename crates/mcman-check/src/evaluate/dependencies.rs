use std::collections::{BTreeMap, HashSet};

use mcman_jar::DependencyKind;

use crate::{
    evaluate::{
        loaded_mods::{LoadedMod, LoadedMods, PresentVersion},
        missing::MissingMod,
        platform::{PlatformComplaint, PlatformMismatch},
        Findings, Runtime,
    },
    finding::{Fix, Problem, Severity},
    metadata::{ModRequirement, Relation, UNKNOWN_VERSION},
};

#[derive(Default)]
pub(super) struct UnmetDependencies<'a> {
    pub(super) platform_complaints: HashSet<PlatformComplaint<'a>>,
    pub missing: BTreeMap<String, MissingMod<'a>>,
}

pub(super) enum DependencyState<'s> {
    Met,
    WrongPlatform(PlatformMismatch<'s>),
    WrongVersion(VersionMismatch<'s>),
    Absent,
}

pub(super) struct VersionMismatch<'s> {
    wanted: &'s ModRequirement,
    copies: &'s [PresentVersion<'s>],
}

impl<'a> UnmetDependencies<'a> {
    pub fn check(
        &mut self,
        mods: &LoadedMods<'a>,
        loaded: LoadedMod<'a>,
        relation: &Relation,
        findings: &mut Findings,
    ) {
        let states: Vec<DependencyState<'_>> = relation
            .any_of
            .iter()
            .map(|wanted| mods.state_of(wanted))
            .collect();
        if states
            .iter()
            .any(|state| matches!(state, DependencyState::Met))
        {
            return;
        }
        let is_optional = relation.kind == DependencyKind::Optional;
        let mut wrong_version = None;

        for state in &states {
            match state {
                DependencyState::WrongPlatform(mismatch) => {
                    self.report_platform(mods, loaded, mismatch, findings);
                    return;
                }
                DependencyState::WrongVersion(mismatch) => wrong_version = Some(mismatch),
                DependencyState::Met | DependencyState::Absent => {}
            }
        }

        if let Some(mismatch) = wrong_version {
            let problem = mismatch.problem(&loaded.metadata.name, is_optional);
            findings.report(Severity::Error, problem, mismatch.fix(), &[loaded.jar]);
        } else if !is_optional && !mods.is_met_by_a_disabled_mod(relation) {
            self.note_missing(loaded, relation);
        }
    }
}

impl VersionMismatch<'_> {
    fn problem(&self, needed_by: &str, is_optional: bool) -> Problem {
        Problem::WrongVersion {
            id: self.wanted.id.clone(),
            needed_by: needed_by.to_owned(),
            versions: self.wanted.versions.to_string(),
            found: self
                .copies
                .iter()
                .map(|copy| copy.version.to_owned())
                .collect(),
            is_optional,
        }
    }

    fn fix(&self) -> Option<Fix> {
        let latest = self.copies.first()?;
        let declaration = latest.jar.declaration.as_ref()?;
        let is_too_old = self.wanted.versions.needs_newer_than(latest.version);

        (declaration.is_updatable && is_too_old).then(|| Fix::Update {
            entry: declaration.entry.name.clone(),
        })
    }
}

impl LoadedMods<'_> {
    fn state_of<'s>(&'s self, wanted: &'s ModRequirement) -> DependencyState<'s> {
        let runtime: &Runtime = self.runtime;
        let loader = runtime.loader;
        let also = runtime
            .game
            .as_deref()
            .and_then(|game| loader.also_accepted_versions(game));
        if wanted.id == "minecraft" {
            let game = self.game_release();
            let also = also.map(|also| also.0);
            return DependencyState::of_platform(wanted, game, also, "Minecraft", "minecraft");
        }
        if Some(wanted.id.as_str()) == loader.own_id() {
            return DependencyState::of_platform(
                wanted,
                runtime.loader_version.as_deref(),
                also.map(|also| also.1),
                loader.title(),
                loader.own_id().unwrap_or_default(),
            );
        }
        if loader.comes_with(&wanted.id) {
            return DependencyState::Met;
        }

        let Some(copies) = self.present.get(&self.key(&wanted.id)) else {
            return DependencyState::Absent;
        };
        let accepted = copies
            .iter()
            .any(|copy| copy.version == UNKNOWN_VERSION || wanted.versions.accepts(copy.version));

        if accepted {
            DependencyState::Met
        } else {
            DependencyState::WrongVersion(VersionMismatch { wanted, copies })
        }
    }

    fn is_met_by_a_disabled_mod(&self, relation: &Relation) -> bool {
        relation.met_by_disabled_mods
            && relation.any_of.iter().any(|wanted| {
                self.disabled.iter().any(|disabled| {
                    disabled.id == wanted.id && wanted.versions.accepts(&disabled.version)
                })
            })
    }
}
