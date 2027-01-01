use mcman_model::platform::{Platform, PlatformKind};

use crate::changelog::{listed_addon::escaped, ChangeLines};

impl ChangeLines {
    pub fn add_platforms(&mut self, before: &[Platform], after: &[Platform]) {
        let mut added: Vec<&Platform> = after.iter().collect();
        let mut removed = Vec::new();
        for old in before {
            let same_kind = added.iter().position(|new| new.kind == old.kind);
            match same_kind.map(|at| added.remove(at)) {
                Some(new) if new.pinned_version() != old.pinned_version() => {
                    self.updated.push(step(old, new));
                }
                Some(_) => {}
                None => removed.push(old),
            }
        }
        if let ([old], [new]) = (&removed[..], &added[..]) {
            if old.kind != PlatformKind::Minecraft && new.kind != PlatformKind::Minecraft {
                self.updated.push(step(old, new));
                return;
            }
        }
        self.added.extend(added.into_iter().map(named));
        self.removed.extend(removed.into_iter().map(named));
    }
}

fn named(platform: &Platform) -> String {
    match platform.pinned_version() {
        Some(version) => format!("{} {}", platform.title(), escaped(&version)),
        None => platform.title().to_owned(),
    }
}

fn step(old: &Platform, new: &Platform) -> String {
    match (old.pinned_version(), new.pinned_version()) {
        (Some(from), Some(to)) if old.kind == new.kind => {
            format!("{} {} to {}", new.title(), escaped(&from), escaped(&to))
        }
        _ => format!("{} to {}", named(old), named(new)),
    }
}
