use std::sync::Arc;

use mcman_model::{
    flat::FlatTarget,
    lockfile::{Entry, Lockfile},
    platform::Platform,
    target::ResolvedTarget,
};

use crate::{
    entry_converter::EntryConverter,
    error::ResolveError,
    locking::LockKey,
    reuse::EntryName,
    targets::{failures::Failures, TargetAttempts},
};

pub(super) fn lock_target(
    index: usize,
    target: &FlatTarget,
    platforms: Vec<Platform>,
    attempts: TargetAttempts,
    lockfile: &mut Lockfile,
    failures: &mut Failures,
) -> ResolvedTarget {
    let converter = EntryConverter {
        platforms: &platforms,
        side: target.target.kind.side(),
    };
    lock_platforms(lockfile, target, &platforms);
    let mut entries = Vec::new();

    for ((addon, folder), attempt) in target.scope.addons().zip(attempts.addons) {
        let addon = &addon.value;
        failures.record(addon, attempt.error, index);
        let Some(resolved) = attempt.entry else {
            continue;
        };
        if addon.source.is_pinned_by_lockfile() {
            let entry = converter.lockfile_entry_of_use(addon, &resolved);
            lockfile.add(addon.source.lock_key(&platforms), entry);
        }
        entries.push(converter.target_entry_of_use(addon, folder, resolved));
    }

    let mut unconvertible = Vec::new();
    for (declared, attempt) in target.scope.includes.iter().zip(attempts.includes) {
        let include = &declared.value;
        failures.record(include, attempt.error, index);
        let Some(resolved) = attempt.entry else {
            continue;
        };
        match converter.target_entries_of_include(include, &resolved) {
            Ok(included) => {
                let entry = converter.lockfile_entry_of_include(include, &resolved);
                lockfile.add(include.lock_key(&platforms), entry);
                entries.extend(included);
            }
            Err(source) => {
                let error = ResolveError::provider(&include.label(), declared.span, source);
                unconvertible.push((include.entry_name(), Arc::new(error)));
            }
        }
    }

    for ((package, folder), attempt) in target.scope.packages().zip(attempts.packages) {
        let package = &package.value;
        failures.record(package, attempt.error, index);
        let Some(resolved) = attempt.entry else {
            continue;
        };
        let entry = converter.lockfile_entry_of_package(package, &resolved);
        lockfile.add(package.lock_key(&platforms), entry);
        entries.push(converter.target_entry_of_package(package, folder, resolved));
    }

    for (name, error) in unconvertible {
        failures.hit(name, error, index);
    }

    ResolvedTarget {
        name: target.target.name.clone(),
        entries,
        platforms,
    }
}

fn lock_platforms(lockfile: &mut Lockfile, target: &FlatTarget, platforms: &[Platform]) {
    let written = target
        .scope
        .platforms
        .iter()
        .map(|platform| &platform.value);

    for written in written.filter(|platform| platform.needs_lookup()) {
        if let Some(answer) = Platform::of_kind(platforms, written.kind) {
            lockfile.add(written.lock_key(platforms), Entry::from(answer));
        }
    }
}
