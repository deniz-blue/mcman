use mcman_model::{
    platform::{Platform, PlatformKind},
    target::ResolvedTarget,
};
use mcman_resolve::identified::IdentifiedFiles;

use crate::diff::Compared;

#[derive(Clone, Debug, PartialEq)]
pub enum PlatformChange {
    Added(Platform),
    Removed(Platform),
    Changed { before: Platform, after: Platform },
}

impl Compared for Platform {
    type Change = PlatformChange;

    fn all_in(target: &ResolvedTarget, _: &IdentifiedFiles) -> Vec<Self> {
        target.platforms.clone()
    }

    fn changes(before: Vec<Self>, after: Vec<Self>) -> Vec<PlatformChange> {
        let mut changes = Vec::new();
        let mut removed = Vec::new();
        let mut added = after.clone();

        for old in before {
            match added.iter().position(|new| new.kind == old.kind) {
                Some(index) => {
                    let new = added.remove(index);
                    if new.pinned_version() != old.pinned_version() {
                        changes.push(PlatformChange::Changed {
                            before: old,
                            after: new,
                        });
                    }
                }
                None => removed.push(old),
            }
        }

        let is_loader = |platform: &Platform| platform.kind != PlatformKind::Minecraft;
        if let ([old], [new]) = (removed.as_slice(), added.as_slice()) {
            if is_loader(old) && is_loader(new) {
                changes.push(PlatformChange::Changed {
                    before: removed.remove(0),
                    after: added.remove(0),
                });
            }
        }

        changes.extend(added.into_iter().map(PlatformChange::Added));
        changes.extend(removed.into_iter().map(PlatformChange::Removed));

        changes
    }

    fn is_subject_of(&self, change: &PlatformChange) -> bool {
        match change {
            PlatformChange::Added(platform) | PlatformChange::Removed(platform) => {
                self.kind == platform.kind
            }
            PlatformChange::Changed { before, after } => {
                self.kind == before.kind || self.kind == after.kind
            }
        }
    }
}
