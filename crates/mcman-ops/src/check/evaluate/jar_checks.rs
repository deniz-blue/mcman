use std::ptr;

use mcman_jar::MetadataFile;
use mcman_types::Side;

use crate::check::{
    evaluate::{loaded_mods::LoadedMods, Findings, TargetJar},
    finding::{Fix, Problem, Severity},
};

impl LoadedMods<'_> {
    pub(super) fn check_jar(&self, installed: &TargetJar, findings: &mut Findings) {
        if let Some(reason) = &installed.jar.unreadable {
            let problem = Problem::Unreadable {
                file: installed.file.clone(),
                reason: reason.clone(),
            };
            findings.report(Severity::Warning, problem, None, &[installed]);
        }
        match self.chosen_file(&installed.jar) {
            Some(read_from) => self.check_side(installed, read_from, findings),
            None => self.check_loader(installed, findings),
        }
    }

    fn check_loader(&self, installed: &TargetJar, findings: &mut Findings) {
        let jar = &installed.jar;
        let loads_a_mod = self
            .mods
            .iter()
            .any(|loaded| ptr::eq(loaded.jar, installed));
        if jar.declared.is_empty() || jar.is_library || loads_a_mod {
            return;
        }
        let mut made_for: Vec<&'static str> = jar
            .declared
            .iter()
            .map(|(file, _)| file.made_for())
            .collect();
        made_for.dedup();
        let problem = Problem::MadeForAnotherLoader {
            file: installed.file.clone(),
            made_for,
            loader: self.runtime.loader.title(),
        };

        findings.report(Severity::Warning, problem, None, &[installed]);
    }

    fn check_side(&self, installed: &TargetJar, read_from: MetadataFile, findings: &mut Findings) {
        let Some([first, rest @ ..]) = installed.jar.mods_in(read_from) else {
            return;
        };
        let side = first.runs_on;
        let is_one_sided = side != Side::Both
            && !side.overlaps(self.runtime.side)
            && rest.iter().all(|metadata| metadata.runs_on == side);

        if !is_one_sided || !self.runtime.warns_about_sides {
            return;
        }
        let fix = installed
            .declaration
            .as_ref()
            .filter(|declaration| declaration.takes_side)
            .map(|declaration| Fix::SetSide {
                entry: declaration.entry.name.clone(),
                side,
            });
        let name = first.name.clone();

        findings.report(
            Severity::Warning,
            Problem::OnlyForOneSide { name, side },
            fix,
            &[installed],
        );
    }
}
