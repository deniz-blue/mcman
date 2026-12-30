use std::sync::Arc;

use mcman_jar::DependencyKind;
use mcman_types::Side;

use crate::check::{
    finding::{Finding, Fix, ManifestEntry, Problem, Severity},
    jar::Jar,
    loader::JarLoader,
};

mod conflicts;
mod dependencies;
mod duplicates;
mod jar_checks;
mod loaded_mods;
mod missing;
mod platform;

use dependencies::UnmetDependencies;
use loaded_mods::LoadedMods;

#[derive(Clone, Debug)]
pub struct TargetJar {
    pub file: String,
    pub folder: String,
    pub side: Side,
    pub jar: Arc<Jar>,
    pub declaration: Option<Declaration>,
}

#[derive(Clone, Debug)]
pub struct Declaration {
    pub entry: ManifestEntry,
    pub is_updatable: bool,
    pub takes_side: bool,
}

pub struct Runtime {
    pub loader: JarLoader,
    pub side: Side,
    pub game: Option<String>,
    pub loader_version: Option<String>,
    pub is_loader_pinned: bool,
    pub warns_about_sides: bool,
}

#[derive(Default)]
pub struct Findings(Vec<Finding>);

impl Findings {
    fn report(
        &mut self,
        severity: Severity,
        problem: Problem,
        fix: Option<Fix>,
        jars: &[&TargetJar],
    ) {
        let mut manifest_entries: Vec<ManifestEntry> = Vec::new();
        for declaration in jars.iter().filter_map(|jar| jar.declaration.as_ref()) {
            if !manifest_entries.contains(&declaration.entry) {
                manifest_entries.push(declaration.entry.clone());
            }
        }
        let finding = Finding {
            severity,
            problem,
            fix,
            manifest_entries,
        };

        if !self.0.contains(&finding) {
            self.0.push(finding);
        }
    }
}

pub fn evaluate(runtime: &Runtime, jars: &[TargetJar]) -> Vec<Finding> {
    let mods = LoadedMods::read(runtime, jars);
    let mut findings = Findings::default();
    for jar in &mods.jars {
        mods.check_jar(jar, &mut findings);
    }
    mods.check_duplicates(&mut findings);

    let mut unmet = UnmetDependencies::default();
    for loaded in mods.checked() {
        let relations = loaded
            .metadata
            .relations
            .iter()
            .filter(|relation| relation.side.overlaps(runtime.side));

        for relation in relations {
            if relation.unless.iter().any(|id| mods.is_present(id)) {
                continue;
            }
            match relation.kind {
                DependencyKind::Required | DependencyKind::Optional => {
                    unmet.check(&mods, loaded, relation, &mut findings);
                }
                DependencyKind::Incompatible | DependencyKind::Discouraged => {
                    mods.check_conflict(loaded, relation, &mut findings);
                }
                DependencyKind::Suggested => {}
            }
        }
    }
    unmet.report_missing(&mods, &mut findings);
    mods.check_api_versions(&mut findings);

    findings.0
}
