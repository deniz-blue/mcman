use mcman_model::{platform::Platform, target::ResolvedTarget};
use mcman_resolve::identified::IdentifiedFiles;

pub mod addon;
pub mod files;
mod identity;
pub mod platform;
pub mod revision;

use crate::diff::addon::AddonChange;
use crate::diff::files::FileChange;
use crate::diff::platform::PlatformChange;
use files::OwnFile;

#[derive(Debug, PartialEq)]
pub struct TargetedChange<T> {
    pub change: T,
    pub only_in: Vec<String>,
}

#[derive(Debug, Default)]
pub struct LockfileDiff {
    pub added_targets: Vec<String>,
    pub removed_targets: Vec<String>,
    pub platforms: Vec<TargetedChange<PlatformChange>>,
    pub addons: Vec<TargetedChange<AddonChange>>,
    pub files: Vec<TargetedChange<FileChange>>,
}

impl LockfileDiff {
    pub fn between(
        before: &[ResolvedTarget],
        after: &[ResolvedTarget],
        identified: &IdentifiedFiles,
    ) -> Self {
        let targets_missing_from =
            |some: &[ResolvedTarget], other: &[ResolvedTarget]| -> Vec<String> {
                some.iter()
                    .filter(|target| !other.iter().any(|held| held.name == target.name))
                    .map(|target| target.name.clone())
                    .collect()
            };
        let (added_targets, removed_targets) = if before.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            (
                targets_missing_from(after, before),
                targets_missing_from(before, after),
            )
        };

        Self {
            added_targets,
            removed_targets,
            platforms: targeted_changes::<Platform>(before, after, identified),
            addons: targeted_changes::<addon::AddonState>(before, after, identified),
            files: targeted_changes::<OwnFile>(before, after, identified),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.added_targets.is_empty()
            && self.removed_targets.is_empty()
            && self.platforms.is_empty()
            && self.addons.is_empty()
            && self.files.is_empty()
    }
}

trait Compared: Sized + Clone + PartialEq {
    type Change: Clone + PartialEq;

    fn all_in(target: &ResolvedTarget, identified: &IdentifiedFiles) -> Vec<Self>;

    fn changes(before: Vec<Self>, after: Vec<Self>) -> Vec<Self::Change>;

    fn is_subject_of(&self, change: &Self::Change) -> bool;
}

struct ChangeInTargets<'a, T> {
    change: T,
    targets: Vec<&'a ResolvedTarget>,
}

impl<'a, T: PartialEq> ChangeInTargets<'a, T> {
    fn record(found: &mut Vec<Self>, change: T, target: &'a ResolvedTarget) {
        match found.iter_mut().find(|known| known.change == change) {
            Some(known) => {
                if !known.targets.iter().any(|held| held.name == target.name) {
                    known.targets.push(target);
                }
            }
            None => found.push(Self {
                change,
                targets: vec![target],
            }),
        }
    }
}

struct TargetItems<'a, I> {
    target: &'a ResolvedTarget,
    items: Vec<I>,
}

impl<'a, I: Compared> TargetItems<'a, I> {
    fn of(targets: &'a [ResolvedTarget], identified: &IdentifiedFiles) -> Vec<Self> {
        targets
            .iter()
            .map(|target| Self {
                target,
                items: I::all_in(target, identified),
            })
            .collect()
    }

    fn named<'s>(among: &'s [Self], name: &str) -> Option<&'s Self> {
        among.iter().find(|held| held.target.name == name)
    }

    fn has_subject_of(&self, change: &I::Change) -> bool {
        self.items.iter().any(|item| item.is_subject_of(change))
    }
}

fn targeted_changes<I: Compared>(
    before: &[ResolvedTarget],
    after: &[ResolvedTarget],
    identified: &IdentifiedFiles,
) -> Vec<TargetedChange<I::Change>> {
    let before = TargetItems::<I>::of(before, identified);
    let after = TargetItems::<I>::of(after, identified);
    let shared: Vec<(&TargetItems<I>, &TargetItems<I>)> = after
        .iter()
        .filter_map(|new| Some((TargetItems::named(&before, &new.target.name)?, new)))
        .collect();
    let mut found = Vec::new();

    for (old, new) in &shared {
        for change in I::changes(old.items.clone(), new.items.clone()) {
            ChangeInTargets::record(&mut found, change, new.target);
        }
    }
    record_unshared(&before, &after, &mut found);

    found
        .into_iter()
        .filter(|found| !found.targets.is_empty())
        .map(|ChangeInTargets { change, targets }| {
            let names: Vec<String> = targets.iter().map(|target| target.name.clone()).collect();
            let left_out = shared.iter().any(|(old, new)| {
                !names.contains(&new.target.name)
                    && (old.has_subject_of(&change) || new.has_subject_of(&change))
            });

            TargetedChange {
                change,
                only_in: if left_out { names } else { Vec::new() },
            }
        })
        .collect()
}

fn record_unshared<'a, I: Compared>(
    before: &[TargetItems<'a, I>],
    after: &[TargetItems<'a, I>],
    found: &mut Vec<ChangeInTargets<'a, I::Change>>,
) {
    let unshared = |held: &'_ [TargetItems<'a, I>], other: &[TargetItems<'a, I>]| {
        held.iter()
            .filter(|held| TargetItems::named(other, &held.target.name).is_none())
            .map(|held| (held.target, held.items.clone()))
            .collect::<Vec<(&'a ResolvedTarget, Vec<I>)>>()
    };
    let removed = unshared(before, after);
    let added = unshared(after, before);
    let all_of = |targets: &[(&ResolvedTarget, Vec<I>)]| -> Vec<I> {
        let mut items = Vec::new();
        for item in targets.iter().flat_map(|(_, items)| items) {
            if !items.contains(item) {
                items.push(item.clone());
            }
        }

        items
    };

    for change in I::changes(all_of(&removed), all_of(&added)) {
        let having = |targets: &[(&'a ResolvedTarget, Vec<I>)]| -> Vec<&'a ResolvedTarget> {
            targets
                .iter()
                .filter(|(_, items)| items.iter().any(|item| item.is_subject_of(&change)))
                .map(|(target, _)| *target)
                .collect()
        };
        let is_anywhere =
            |held: &[TargetItems<I>]| held.iter().any(|target| target.has_subject_of(&change));
        let (in_removed, in_added) = (having(&removed), having(&added));
        let targets = match (in_removed.is_empty(), in_added.is_empty()) {
            (false, false) => in_added,
            (true, false) if !is_anywhere(before) => in_added,
            (false, true) if !is_anywhere(after) => in_removed,
            _ => continue,
        };

        for target in targets {
            ChangeInTargets::record(found, change.clone(), target);
        }
    }
}
