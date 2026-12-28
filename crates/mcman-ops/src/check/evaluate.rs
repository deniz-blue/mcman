use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

use mcman_jar::{DependencyKind, MetadataFile};
use mcman_types::Side;
use mvn_version::ComparableVersion;

use crate::check::{
    jar::Jar,
    loader::{JarLoader, SecondCopy},
    metadata::{ModMetadata, Relation, WantedMod, UNKNOWN_VERSION},
    version::VersionRule,
    Finding, Fix, ManifestEntry, Problem, Severity,
};

const SINYTRA_CONNECTOR: [&str; 2] = ["connector", "connectormod"];

#[derive(Clone, Debug)]
pub struct TargetJar {
    pub file: String,
    pub folder: String,
    pub side: Side,
    pub jar: Arc<Jar>,
    pub declared_in: Option<Declaration>,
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

#[derive(Clone, Copy)]
struct Loaded<'a> {
    metadata: &'a ModMetadata,
    jar: usize,
    read_from: MetadataFile,
    is_top_level: bool,
}

struct PresentVersion<'a> {
    version: &'a str,
    jar: usize,
}

enum DependencyState<'a> {
    Met,
    WrongPlatform {
        platform: &'static str,
        platform_entry: &'static str,
        found: &'a str,
    },
    WrongVersion(Vec<PresentVersion<'a>>),
    Absent,
}

struct MissingMod {
    needed_by: Vec<String>,
    versions: Vec<Option<String>>,
    jars: Vec<usize>,
}

type CopiesById<'a> = BTreeMap<&'a str, Vec<Loaded<'a>>>;

struct Twice<'a> {
    id: &'a str,
    copies: Vec<Loaded<'a>>,
    second_copy: SecondCopy,
}

enum Complaint {
    AlreadyMade,
    New(Problem, Option<Fix>),
    NothingThere,
}

fn note_missing(
    missing: &mut BTreeMap<String, MissingMod>,
    loaded: Loaded<'_>,
    relation: &Relation,
) {
    let ids: Vec<&str> = relation
        .any_of
        .iter()
        .map(|wanted| wanted.id.as_str())
        .collect();
    let versions = match relation.any_of.as_slice() {
        [wanted] if !wanted.versions.accepts_anything() => Some(wanted.versions.to_string()),
        _ => None,
    };
    let needed = missing
        .entry(ids.join(" or "))
        .or_insert_with(|| MissingMod {
            needed_by: Vec::new(),
            versions: Vec::new(),
            jars: Vec::new(),
        });
    if !needed.jars.contains(&loaded.jar) {
        needed.jars.push(loaded.jar);
    }
    let needed_by = &loaded.metadata.name;
    if !needed.needed_by.contains(needed_by) {
        needed.needed_by.push(needed_by.clone());
        needed.versions.push(versions);
    }
}

struct LoaderCheck<'a> {
    runtime: &'a Runtime,
    jars: Vec<&'a TargetJar>,
    loaded: Vec<Loaded<'a>>,
    disabled: Vec<&'a ModMetadata>,
    present: HashMap<String, Vec<PresentVersion<'a>>>,
    platform_complaints: HashSet<(usize, &'static str, String)>,
    findings: Vec<Finding>,
    has_connector: bool,
}

pub fn evaluate(runtime: &Runtime, jars: &[TargetJar]) -> Vec<Finding> {
    let jars: Vec<&TargetJar> = jars
        .iter()
        .filter(|jar| jar.folder == runtime.loader.folder() && jar.side.overlaps(runtime.side))
        .collect();
    let has_connector = !matches!(runtime.loader, JarLoader::Fabric | JarLoader::Quilt)
        && runtime.loader.runs_mods()
        && jars.iter().any(|jar| holds_connector(&jar.jar));
    let mut mods = LoaderCheck {
        runtime,
        has_connector,
        jars,
        loaded: Vec::new(),
        disabled: Vec::new(),
        present: HashMap::new(),
        platform_complaints: HashSet::new(),
        findings: Vec::new(),
    };

    mods.load();
    mods.find_second_copies();
    mods.index_present();
    mods.check_relations();
    mods.check_api_versions();

    mods.findings
}

fn platform_state<'a>(
    versions: &VersionRule,
    found: Option<&'a str>,
    also_accepted: Option<&str>,
    platform: &'static str,
    platform_entry: &'static str,
) -> DependencyState<'a> {
    let is_accepted = also_accepted.is_some_and(|also| versions.accepts(also));

    match found {
        Some(found) if !is_accepted && !versions.accepts(found) => DependencyState::WrongPlatform {
            platform,
            platform_entry,
            found,
        },
        _ => DependencyState::Met,
    }
}

fn latest_first(left: &str, right: &str) -> std::cmp::Ordering {
    ComparableVersion::new(right).cmp(&ComparableVersion::new(left))
}

fn is_release(version: &str) -> bool {
    version
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

impl<'a> LoaderCheck<'a> {
    fn load(&mut self) {
        for index in 0..self.jars.len() {
            let installed: &'a TargetJar = self.jars[index];
            let jar: &'a Jar = &installed.jar;
            let chosen = self.chosen_file(jar);
            let held_before = self.loaded.len();

            if let Some(reason) = &jar.unreadable {
                self.report(
                    Severity::Warning,
                    Problem::Unreadable {
                        file: installed.file.clone(),
                        reason: reason.clone(),
                    },
                    None,
                    &[index],
                );
            }
            self.load_jar(index, jar, chosen, true);

            if chosen.is_none() {
                self.check_loader(index, jar, held_before);
            } else {
                self.check_side(index, jar, chosen);
            }
        }
    }

    fn chosen_file(&self, jar: &Jar) -> Option<MetadataFile> {
        let read = self
            .runtime
            .loader
            .metadata_files(self.runtime.game.as_deref());
        let connected = self.has_connector.then_some(MetadataFile::FabricModJson);

        read.iter()
            .copied()
            .chain(connected)
            .find(|file| jar.declared_in(*file).is_some())
    }

    fn load_jar(
        &mut self,
        index: usize,
        jar: &'a Jar,
        chosen: Option<MetadataFile>,
        is_top_level: bool,
    ) {
        let mut runs_nested = true;

        if let Some(read_from) = chosen {
            let checks_environment = matches!(
                read_from,
                MetadataFile::FabricModJson | MetadataFile::QuiltModJson
            );

            for metadata in jar.declared_in(read_from).unwrap_or_default() {
                if checks_environment && !metadata.runs_on.overlaps(self.runtime.side) {
                    self.disabled.push(metadata);
                    runs_nested = false;
                    continue;
                }
                self.loaded.push(Loaded {
                    metadata,
                    jar: index,
                    read_from,
                    is_top_level,
                });
            }
        }

        if !runs_nested {
            return;
        }
        for (nesting, inner) in &jar.nested {
            if self.runtime.loader.loads_nested(*nesting, chosen) {
                let chosen = self.chosen_file(inner);
                self.load_jar(index, inner, chosen, false);
            }
        }
    }

    fn check_loader(&mut self, index: usize, jar: &Jar, held_before: usize) {
        if jar.declared.is_empty() || jar.is_library || self.loaded.len() > held_before {
            return;
        }
        let mut made_for: Vec<&'static str> = jar
            .declared
            .iter()
            .map(|(file, _)| file.made_for())
            .collect();
        made_for.dedup();
        let problem = Problem::MadeForAnotherLoader {
            file: self.jars[index].file.clone(),
            made_for,
            loader: self.runtime.loader.title(),
        };

        self.report(Severity::Warning, problem, None, &[index]);
    }

    fn check_side(&mut self, index: usize, jar: &Jar, chosen: Option<MetadataFile>) {
        let declared = chosen.and_then(|file| jar.declared_in(file));
        let Some([first, rest @ ..]) = declared else {
            return;
        };
        let side = first.runs_on;
        let is_one_sided = side != Side::Both
            && !side.overlaps(self.runtime.side)
            && rest.iter().all(|metadata| metadata.runs_on == side);

        if !is_one_sided || !self.runtime.warns_about_sides {
            return;
        }
        let fix = self.jars[index]
            .declared_in
            .as_ref()
            .filter(|declaration| declaration.takes_side)
            .map(|declaration| Fix::SetSide {
                entry: declaration.entry.name.clone(),
                side,
            });
        let name = first.name.clone();

        self.report(
            Severity::Warning,
            Problem::OnlyForOneSide { name, side },
            fix,
            &[index],
        );
    }

    fn find_second_copies(&mut self) {
        let (own, provided) = self.top_level_copies();
        let mut twice = self.installed_twice(&own);
        twice.extend(self.provided_twice(&own, &provided));

        for second in twice {
            self.report_second_copy(second);
        }
    }

    fn top_level_copies(&self) -> (CopiesById<'a>, CopiesById<'a>) {
        let loader = self.runtime.loader;
        let mut own = CopiesById::new();
        let mut provided = CopiesById::new();

        for loaded in self.loaded.iter().filter(|loaded| loaded.is_top_level) {
            let copies: &mut Vec<Loaded<'a>> = own.entry(&loaded.metadata.id).or_default();
            if copies.iter().all(|held| held.jar != loaded.jar) {
                copies.push(*loaded);
            }
            if matches!(loader, JarLoader::Fabric | JarLoader::Quilt) {
                for alias in &loaded.metadata.provides {
                    provided.entry(&alias.id).or_default().push(*loaded);
                }
            }
        }

        (own, provided)
    }

    fn installed_twice(&self, own: &CopiesById<'a>) -> Vec<Twice<'a>> {
        let repeated = own.iter().filter(|(_, copies)| copies.len() > 1);

        repeated
            .map(|(id, copies)| {
                let is_second_entry = copies.iter().any(|copy| {
                    self.loaded
                        .iter()
                        .find(|loaded| loaded.jar == copy.jar && loaded.is_top_level)
                        .is_some_and(|first| first.metadata.id != *id)
                });
                let second_copy = if is_second_entry {
                    SecondCopy::Refused
                } else {
                    self.runtime.loader.second_copy()
                };

                Twice {
                    id,
                    copies: copies.clone(),
                    second_copy,
                }
            })
            .collect()
    }

    fn provided_twice(&self, own: &CopiesById<'a>, provided: &CopiesById<'a>) -> Vec<Twice<'a>> {
        let mut twice = Vec::new();

        for (id, providers) in provided {
            let mut copies = own.get(id).cloned().unwrap_or_default();
            let owners = copies.len();
            for provider in providers {
                if copies.iter().all(|held| held.jar != provider.jar) {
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
            twice.push(Twice {
                id,
                copies,
                second_copy,
            });
        }

        twice
    }

    fn report_second_copy(&mut self, second: Twice<'a>) {
        let Twice {
            id,
            mut copies,
            second_copy,
        } = second;
        copies.sort_by(|left, right| latest_first(&left.metadata.version, &right.metadata.version));
        let file = |copy: &Loaded<'_>| self.jars[copy.jar].file.clone();
        let problem = Problem::SameModTwice {
            id: id.to_owned(),
            files: copies.iter().map(file).collect(),
            loads: (second_copy == SecondCopy::OlderIgnored).then(|| file(&copies[0])),
            is_refused: second_copy == SecondCopy::Refused,
        };
        let severity = match second_copy {
            SecondCopy::Refused => Severity::Error,
            SecondCopy::OlderIgnored | SecondCopy::OneIgnored => Severity::Warning,
        };
        let jars: Vec<usize> = copies.iter().map(|copy| copy.jar).collect();

        self.report(severity, problem, None, &jars);
    }

    fn key(&self, id: &str) -> String {
        if self.runtime.loader.runs_mods() {
            id.to_owned()
        } else {
            id.to_lowercase()
        }
    }

    fn index_present(&mut self) {
        let mut present: HashMap<String, Vec<PresentVersion<'a>>> = HashMap::new();

        for loaded in &self.loaded {
            let metadata: &'a ModMetadata = loaded.metadata;
            let own = (&metadata.id, &metadata.version);
            let provided = metadata
                .provides
                .iter()
                .map(|alias| (&alias.id, &alias.version));

            for (id, version) in std::iter::once(own).chain(provided) {
                present
                    .entry(self.key(id))
                    .or_default()
                    .push(PresentVersion {
                        version,
                        jar: loaded.jar,
                    });
            }
        }

        for copies in present.values_mut() {
            copies.sort_by(|left, right| latest_first(left.version, right.version));
            if matches!(self.runtime.loader, JarLoader::NeoForge | JarLoader::Forge) {
                copies.truncate(1);
            }
        }
        self.present = present;
    }

    fn checked_mods(&self) -> Vec<Loaded<'a>> {
        let loader = self.runtime.loader;
        let is_foreign = |loaded: &Loaded<'_>| {
            !matches!(loader, JarLoader::Fabric | JarLoader::Quilt)
                && loaded.read_from == MetadataFile::FabricModJson
        };
        let newer_than = |left: &Loaded<'_>, right: &Loaded<'_>| {
            latest_first(&left.metadata.version, &right.metadata.version).is_lt()
        };
        let checks_nested = matches!(loader, JarLoader::NeoForge | JarLoader::Forge);
        let mut checked: Vec<Loaded<'a>> = Vec::new();

        for loaded in &self.loaded {
            if is_foreign(loaded) || !(checks_nested || loaded.is_top_level) {
                continue;
            }
            let held = checked.iter_mut().find(|held| {
                loader.second_copy() == SecondCopy::OlderIgnored
                    && held.metadata.id == loaded.metadata.id
            });
            match held {
                Some(held) if newer_than(loaded, held) => *held = *loaded,
                Some(_) => {}
                None => checked.push(*loaded),
            }
        }

        checked
    }

    fn check_relations(&mut self) {
        let mut missing: BTreeMap<String, MissingMod> = BTreeMap::new();

        for loaded in self.checked_mods() {
            let metadata = loaded.metadata;
            let relations = metadata
                .relations
                .iter()
                .filter(|relation| relation.side.overlaps(self.runtime.side));

            for relation in relations {
                if relation.unless.iter().any(|id| self.is_present(id)) {
                    continue;
                }
                match relation.kind {
                    DependencyKind::Required | DependencyKind::Optional => {
                        self.check_dependency(&mut missing, loaded, relation);
                    }
                    DependencyKind::Incompatible | DependencyKind::Discouraged => {
                        self.check_conflict(loaded, relation);
                    }
                    DependencyKind::Suggested => {}
                }
            }
        }

        for (id, mut needed) in missing {
            needed.versions.dedup();
            let versions = match needed.versions.as_slice() {
                [versions] => versions.clone(),
                _ => None,
            };
            let fix = self.in_another_format(&id);
            let problem = Problem::MissingDependency {
                id,
                needed_by: needed.needed_by,
                versions,
            };

            self.report(Severity::Error, problem, fix, &needed.jars);
        }
    }

    fn is_present(&self, id: &str) -> bool {
        self.runtime.loader.comes_with(id) || self.present.contains_key(&self.key(id))
    }

    fn state_of(&self, wanted: &WantedMod) -> DependencyState<'a> {
        let runtime: &'a Runtime = self.runtime;
        let loader = runtime.loader;
        let also = runtime
            .game
            .as_deref()
            .and_then(|game| loader.also_accepted_versions(game));
        if wanted.id == "minecraft" {
            let game = self.game_release();
            let also = also.map(|also| also.0);
            return platform_state(&wanted.versions, game, also, "Minecraft", "minecraft");
        }
        if Some(wanted.id.as_str()) == loader.own_id() {
            let version = runtime.loader_version.as_deref();
            return platform_state(
                &wanted.versions,
                version,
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
            DependencyState::WrongVersion(
                copies
                    .iter()
                    .map(|copy| PresentVersion {
                        version: copy.version,
                        jar: copy.jar,
                    })
                    .collect(),
            )
        }
    }

    fn game_release(&self) -> Option<&'a str> {
        let runtime: &'a Runtime = self.runtime;

        runtime.game.as_deref().filter(|game| is_release(game))
    }

    fn check_dependency(
        &mut self,
        missing: &mut BTreeMap<String, MissingMod>,
        loaded: Loaded<'a>,
        relation: &Relation,
    ) {
        let outcomes: Vec<(&WantedMod, DependencyState<'a>)> = relation
            .any_of
            .iter()
            .map(|wanted| (wanted, self.state_of(wanted)))
            .collect();
        let is_met = outcomes
            .iter()
            .any(|(_, outcome)| matches!(outcome, DependencyState::Met));
        if is_met {
            return;
        }
        let is_optional = relation.kind == DependencyKind::Optional;

        match self.complaint_about(loaded, outcomes, is_optional) {
            Complaint::AlreadyMade => {}
            Complaint::New(problem, fix) => {
                self.report(Severity::Error, problem, fix, &[loaded.jar]);
            }
            Complaint::NothingThere => {
                if !is_optional && !self.is_met_by_a_disabled_mod(relation) {
                    note_missing(missing, loaded, relation);
                }
            }
        }
    }

    fn complaint_about(
        &mut self,
        loaded: Loaded<'a>,
        outcomes: Vec<(&WantedMod, DependencyState<'a>)>,
        is_optional: bool,
    ) -> Complaint {
        let needed_by = &loaded.metadata.name;
        let mut complaint = Complaint::NothingThere;

        for (wanted, outcome) in outcomes {
            match outcome {
                DependencyState::WrongPlatform {
                    platform,
                    platform_entry,
                    found,
                } => {
                    let made = (loaded.jar, platform, wanted.versions.to_string());
                    if !self.platform_complaints.insert(made) {
                        return Complaint::AlreadyMade;
                    }
                    let fix = self.platform_fix(loaded.jar, wanted, platform_entry, found);
                    let problem = Problem::WrongPlatformVersion {
                        platform,
                        needed_by: needed_by.clone(),
                        versions: wanted.versions.to_string(),
                        found: found.to_owned(),
                    };

                    return Complaint::New(problem, fix);
                }
                DependencyState::WrongVersion(copies) => {
                    let fix = copies.first().and_then(|latest| {
                        let declaration = self.jars[latest.jar].declared_in.as_ref()?;
                        let is_too_old = wanted.versions.needs_newer_than(latest.version);

                        (declaration.is_updatable && is_too_old).then(|| Fix::Update {
                            entry: declaration.entry.name.clone(),
                        })
                    });
                    let problem = Problem::WrongVersion {
                        id: wanted.id.clone(),
                        needed_by: needed_by.clone(),
                        versions: wanted.versions.to_string(),
                        found: copies.iter().map(|copy| copy.version.to_owned()).collect(),
                        is_optional,
                    };
                    complaint = Complaint::New(problem, fix);
                }
                DependencyState::Met | DependencyState::Absent => {}
            }
        }

        complaint
    }

    fn is_met_by_a_disabled_mod(&self, relation: &Relation) -> bool {
        relation.met_by_disabled_mods
            && relation.any_of.iter().any(|wanted| {
                self.disabled.iter().any(|disabled| {
                    disabled.id == wanted.id && wanted.versions.accepts(&disabled.version)
                })
            })
    }

    fn platform_fix(
        &self,
        jar: usize,
        wanted: &WantedMod,
        platform_entry: &str,
        found: &str,
    ) -> Option<Fix> {
        let needs_newer = wanted.versions.needs_newer_than(found);

        if platform_entry != "minecraft" && needs_newer && !self.runtime.is_loader_pinned {
            return Some(Fix::Update {
                entry: platform_entry.to_owned(),
            });
        }

        let declaration = self.jars[jar].declared_in.as_ref()?;
        (declaration.is_updatable && !needs_newer).then(|| Fix::Update {
            entry: declaration.entry.name.clone(),
        })
    }

    fn check_conflict(&mut self, loaded: Loaded<'a>, relation: &Relation) {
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
            let found = match wanted.id.as_str() {
                "minecraft" => self
                    .game_release()
                    .filter(|game| wanted.versions.accepts(game))
                    .map(|game| ("Minecraft".to_owned(), game.to_owned())),
                id => self.present.get(&self.key(id)).and_then(|copies| {
                    let all_match = copies
                        .iter()
                        .all(|copy| wanted.versions.accepts(copy.version));
                    let latest = copies.first().filter(|_| all_match)?;

                    Some((self.name_of(id, latest.jar), latest.version.to_owned()))
                }),
            };
            let Some((with, version)) = found else {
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
                _ => (
                    Severity::Warning,
                    Problem::Conflicting {
                        declared_by,
                        with,
                        version,
                    },
                ),
            };

            self.report(severity, problem, None, &[loaded.jar]);
        }
    }

    fn name_of(&self, id: &str, jar: usize) -> String {
        self.loaded
            .iter()
            .find(|loaded| loaded.jar == jar && self.key(&loaded.metadata.id) == self.key(id))
            .map_or_else(|| id.to_owned(), |loaded| loaded.metadata.name.clone())
    }

    fn check_api_versions(&mut self) {
        if !matches!(self.runtime.loader, JarLoader::Bukkit | JarLoader::Paper) {
            return;
        }
        let Some(game) = self.game_release() else {
            return;
        };
        let too_new: Vec<(usize, Problem)> = self
            .checked_mods()
            .into_iter()
            .filter_map(|loaded| {
                let api = loaded.metadata.api_version.as_deref()?;
                let is_newer =
                    is_release(api) && ComparableVersion::new(api) > ComparableVersion::new(game);

                is_newer.then(|| {
                    let problem = Problem::WrongPlatformVersion {
                        platform: "Minecraft",
                        needed_by: loaded.metadata.name.clone(),
                        versions: format!("{api} or newer"),
                        found: game.to_owned(),
                    };
                    (loaded.jar, problem)
                })
            })
            .collect();

        for (jar, problem) in too_new {
            self.report(Severity::Error, problem, None, &[jar]);
        }
    }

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

    fn report(&mut self, severity: Severity, problem: Problem, fix: Option<Fix>, jars: &[usize]) {
        let mut manifest_entries: Vec<ManifestEntry> = Vec::new();
        for declaration in jars
            .iter()
            .filter_map(|&jar| self.jars[jar].declared_in.as_ref())
        {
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

        if !self.findings.contains(&finding) {
            self.findings.push(finding);
        }
    }
}

fn holds_connector(jar: &Jar) -> bool {
    let declares = jar.declared.iter().any(|(_, mods)| {
        mods.iter()
            .any(|metadata| SINYTRA_CONNECTOR.contains(&metadata.id.as_str()))
    });

    declares || jar.nested.iter().any(|(_, inner)| holds_connector(inner))
}
