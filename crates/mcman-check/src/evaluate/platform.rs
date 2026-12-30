use mvn_version::ComparableVersion;

use crate::{
    evaluate::{
        dependencies::{DependencyState, UnmetDependencies},
        loaded_mods::{is_release, LoadedMod, LoadedMods},
        Findings, TargetJar,
    },
    finding::{Fix, Problem, Severity},
    loader::JarLoader,
    metadata::ModRequirement,
};

#[derive(PartialEq, Eq, Hash)]
pub(super) struct PlatformComplaint<'a> {
    file: &'a str,
    platform: &'static str,
    versions: String,
}

pub(super) struct PlatformMismatch<'s> {
    wanted: &'s ModRequirement,
    platform: &'static str,
    platform_entry: &'static str,
    found: &'s str,
}

impl<'s> DependencyState<'s> {
    pub fn of_platform(
        wanted: &'s ModRequirement,
        found: Option<&'s str>,
        also_accepted: Option<&str>,
        platform: &'static str,
        platform_entry: &'static str,
    ) -> Self {
        let is_accepted = also_accepted.is_some_and(|also| wanted.versions.accepts(also));

        match found {
            Some(found) if !is_accepted && !wanted.versions.accepts(found) => {
                Self::WrongPlatform(PlatformMismatch {
                    wanted,
                    platform,
                    platform_entry,
                    found,
                })
            }
            _ => Self::Met,
        }
    }
}

impl<'a> UnmetDependencies<'a> {
    pub(super) fn report_platform(
        &mut self,
        mods: &LoadedMods<'a>,
        loaded: LoadedMod<'a>,
        mismatch: &PlatformMismatch<'_>,
        findings: &mut Findings,
    ) {
        let versions = mismatch.wanted.versions.to_string();
        let complaint = PlatformComplaint {
            file: &loaded.jar.file,
            platform: mismatch.platform,
            versions: versions.clone(),
        };
        if !self.platform_complaints.insert(complaint) {
            return;
        }
        let fix = mods.platform_fix(loaded.jar, mismatch);
        let problem = Problem::WrongPlatformVersion {
            platform: mismatch.platform,
            needed_by: loaded.metadata.name.clone(),
            versions,
            found: mismatch.found.to_owned(),
        };

        findings.report(Severity::Error, problem, fix, &[loaded.jar]);
    }
}

impl LoadedMods<'_> {
    fn platform_fix(&self, jar: &TargetJar, mismatch: &PlatformMismatch<'_>) -> Option<Fix> {
        let needs_newer = mismatch.wanted.versions.needs_newer_than(mismatch.found);

        if mismatch.platform_entry != "minecraft" && needs_newer && !self.runtime.is_loader_pinned {
            return Some(Fix::Update {
                entry: mismatch.platform_entry.to_owned(),
            });
        }

        let declaration = jar.declaration.as_ref()?;
        (declaration.is_updatable && !needs_newer).then(|| Fix::Update {
            entry: declaration.entry.name.clone(),
        })
    }

    pub(super) fn check_api_versions(&self, findings: &mut Findings) {
        if !matches!(self.runtime.loader, JarLoader::Bukkit | JarLoader::Paper) {
            return;
        }
        let Some(game) = self.game_release() else {
            return;
        };

        for loaded in self.checked() {
            let Some(api) = loaded.metadata.api_version.as_deref() else {
                continue;
            };
            if is_release(api) && ComparableVersion::new(api) > ComparableVersion::new(game) {
                let problem = Problem::WrongPlatformVersion {
                    platform: "Minecraft",
                    needed_by: loaded.metadata.name.clone(),
                    versions: format!("{api} or newer"),
                    found: game.to_owned(),
                };
                findings.report(Severity::Error, problem, None, &[loaded.jar]);
            }
        }
    }
}
