use std::{cmp::Ordering, collections::HashMap};

use mcman_jar::MetadataFile;
use mvn_version::ComparableVersion;

use crate::check::{
    evaluate::{Runtime, TargetJar},
    jar::Jar,
    loader::{JarLoader, SecondCopy},
    metadata::ModMetadata,
};

const SINYTRA_CONNECTOR: [&str; 2] = ["connector", "connectormod"];

pub(super) struct LoadedMods<'a> {
    pub runtime: &'a Runtime,
    pub jars: Vec<&'a TargetJar>,
    pub mods: Vec<LoadedMod<'a>>,
    pub disabled: Vec<&'a ModMetadata>,
    pub present: HashMap<String, Vec<PresentVersion<'a>>>,
    has_connector: bool,
}

#[derive(Clone, Copy)]
pub(super) struct LoadedMod<'a> {
    pub metadata: &'a ModMetadata,
    pub jar: &'a TargetJar,
    pub read_from: MetadataFile,
    pub is_top_level: bool,
}

#[derive(Clone, Copy)]
pub(super) struct PresentVersion<'a> {
    pub version: &'a str,
    pub jar: &'a TargetJar,
}

pub(super) fn latest_first(left: &str, right: &str) -> Ordering {
    ComparableVersion::new(right).cmp(&ComparableVersion::new(left))
}

pub(super) fn is_release(version: &str) -> bool {
    version
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

impl<'a> LoadedMods<'a> {
    pub fn read(runtime: &'a Runtime, jars: &'a [TargetJar]) -> Self {
        let jars: Vec<&TargetJar> = jars
            .iter()
            .filter(|jar| jar.folder == runtime.loader.folder() && jar.side.overlaps(runtime.side))
            .collect();
        let has_connector = !matches!(runtime.loader, JarLoader::Fabric | JarLoader::Quilt)
            && runtime.loader.runs_mods()
            && jars.iter().any(|installed| installed.jar.holds_connector());
        let mut mods = Self {
            runtime,
            has_connector,
            jars,
            mods: Vec::new(),
            disabled: Vec::new(),
            present: HashMap::new(),
        };
        for index in 0..mods.jars.len() {
            let installed = mods.jars[index];
            mods.load(installed, &installed.jar, true);
        }
        mods.index_present();

        mods
    }

    pub fn chosen_file(&self, jar: &Jar) -> Option<MetadataFile> {
        let read = self
            .runtime
            .loader
            .metadata_files(self.runtime.game.as_deref());
        let connected = self.has_connector.then_some(MetadataFile::FabricModJson);

        read.iter()
            .copied()
            .chain(connected)
            .find(|file| jar.mods_in(*file).is_some())
    }

    fn load(&mut self, installed: &'a TargetJar, jar: &'a Jar, is_top_level: bool) {
        let chosen = self.chosen_file(jar);
        let mut runs_nested = true;

        if let Some(read_from) = chosen {
            let checks_environment = matches!(
                read_from,
                MetadataFile::FabricModJson | MetadataFile::QuiltModJson
            );

            for metadata in jar.mods_in(read_from).unwrap_or_default() {
                if checks_environment && !metadata.runs_on.overlaps(self.runtime.side) {
                    self.disabled.push(metadata);
                    runs_nested = false;
                    continue;
                }
                self.mods.push(LoadedMod {
                    metadata,
                    jar: installed,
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
                self.load(installed, inner, false);
            }
        }
    }

    fn index_present(&mut self) {
        let mut present: HashMap<String, Vec<PresentVersion<'a>>> = HashMap::new();

        for loaded in &self.mods {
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

    pub fn checked(&self) -> Vec<LoadedMod<'a>> {
        let loader = self.runtime.loader;
        let is_foreign = |loaded: &LoadedMod<'_>| {
            !matches!(loader, JarLoader::Fabric | JarLoader::Quilt)
                && loaded.read_from == MetadataFile::FabricModJson
        };
        let newer_than = |left: &LoadedMod<'_>, right: &LoadedMod<'_>| {
            latest_first(&left.metadata.version, &right.metadata.version).is_lt()
        };
        let checks_nested = matches!(loader, JarLoader::NeoForge | JarLoader::Forge);
        let mut checked: Vec<LoadedMod<'a>> = Vec::new();

        for loaded in &self.mods {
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

    pub fn key(&self, id: &str) -> String {
        if self.runtime.loader.runs_mods() {
            id.to_owned()
        } else {
            id.to_lowercase()
        }
    }

    pub fn is_present(&self, id: &str) -> bool {
        self.runtime.loader.comes_with(id) || self.present.contains_key(&self.key(id))
    }

    pub fn game_release(&self) -> Option<&'a str> {
        let runtime: &'a Runtime = self.runtime;

        runtime.game.as_deref().filter(|game| is_release(game))
    }
}

impl Jar {
    fn holds_connector(&self) -> bool {
        let declares = self.declared.iter().any(|(_, mods)| {
            mods.iter()
                .any(|metadata| SINYTRA_CONNECTOR.contains(&metadata.id.as_str()))
        });

        declares || self.nested.iter().any(|(_, inner)| inner.holds_connector())
    }
}
