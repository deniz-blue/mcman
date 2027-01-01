use std::collections::BTreeMap;

use mcman_model::{
    addons::{Addon, AddonSource},
    flat::FlatTarget,
    lockfile::{Entry, Lockfile},
    manifest::{Include, Package, PackageInput},
    platform::{Platform, PlatformKind},
    target::ResolvedTarget,
};

use crate::{entry_converter::EntryConverter, locking::key::LockKey, outputs::PackageOutput};

#[derive(Clone, Copy)]
pub struct LockedLines<'a> {
    lockfile: &'a Lockfile,
}

impl<'a> LockedLines<'a> {
    pub fn of(lockfile: &'a Lockfile) -> Self {
        Self { lockfile }
    }

    pub fn platform(&self, written: &Platform, platforms: &[Platform]) -> Option<Platform> {
        if !written.needs_lookup() {
            return Some(written.clone());
        }

        Some(self.entry(written, platforms)?.to_platform(written.kind))
    }

    pub fn addon(&self, addon: &Addon, platforms: &[Platform]) -> Option<Entry> {
        if !addon.source.is_pinned_by_lockfile() {
            return None;
        }
        let entry = self.entry(&addon.source, platforms)?;

        Some(answering(entry, &addon.source))
    }

    pub fn include(&self, include: &Include, platforms: &[Platform]) -> Option<&'a Entry> {
        let entry = self.entry(include, platforms)?;
        let has_the_pack = entry.input.values().any(|input| !input.output.is_empty());

        has_the_pack.then_some(entry)
    }

    pub fn package(&self, package: &Package, platforms: &[Platform]) -> Option<Entry> {
        let entry = self.entry(package, platforms)?;
        let inputs: BTreeMap<String, Entry> = package
            .inputs
            .iter()
            .filter_map(|input| {
                let key = input.value.lock_key(platforms);
                let held = entry.input.get(&key)?;

                Some((key, answering(held, &input.value.source)))
            })
            .collect();
        let found = PackageOutput::of(package, platforms, &inputs);
        let output = entry.output.iter().cloned();
        let output = output
            .map(|file| found.completed_from_inputs(file))
            .collect();

        Some(Entry {
            input: inputs,
            output,
            ..Entry::default()
        })
    }

    pub fn package_input(
        &self,
        package_key: &str,
        input: &PackageInput,
        platforms: &[Platform],
    ) -> Option<Entry> {
        let key = input.lock_key(platforms);
        let own = self.lockfile.entries.get(package_key);
        let found = own.and_then(|own| own.input.get(&key)).or_else(|| {
            let mut entries = self.lockfile.entries.values();

            entries.find_map(|entry| entry.input.get(&key))
        })?;

        Some(answering(found, &input.source))
    }

    pub fn target(&self, flat: &FlatTarget) -> ResolvedTarget {
        let scope = &flat.scope;
        let written = scope.platforms.iter().map(|platform| &platform.value);
        let minecraft: Vec<Platform> = written
            .clone()
            .filter(|platform| platform.kind == PlatformKind::Minecraft)
            .filter_map(|platform| self.platform(platform, &[]))
            .collect();
        let platforms: Vec<Platform> = written
            .filter_map(|platform| self.platform(platform, &minecraft))
            .collect();
        let converter = EntryConverter {
            platforms: &platforms,
            side: flat.target.kind.side(),
        };
        let uses = scope.addons().filter_map(|(addon, folder)| {
            let locked = self.addon(&addon.value, &platforms)?;

            Some(converter.target_entry_of_use(&addon.value, folder, locked))
        });
        let includes = scope.includes.iter().filter_map(|include| {
            let locked = self.include(&include.value, &platforms)?;

            converter
                .target_entries_of_include(&include.value, locked)
                .ok()
        });
        let packages = scope.packages().filter_map(|(package, folder)| {
            let locked = self.package(&package.value, &platforms)?;

            Some(converter.target_entry_of_package(&package.value, folder, locked))
        });
        let entries = uses.chain(includes.flatten()).chain(packages).collect();

        ResolvedTarget {
            name: flat.target.name.clone(),
            entries,
            platforms,
        }
    }

    fn entry(&self, line: &impl LockKey, platforms: &[Platform]) -> Option<&'a Entry> {
        self.lockfile.entries.get(&line.lock_key(platforms))
    }
}

fn answering(entry: &Entry, written: &AddonSource) -> Entry {
    let mut entry = entry.clone();
    entry.addon.get_or_insert_with(|| written.clone());

    entry
}
