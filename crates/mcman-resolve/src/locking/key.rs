use mcman_kdl::{KdlNamedNode, KdlNode};
use mcman_model::{
    addons::{AddonMeta, AddonSource},
    lockfile::{key_of, line_of},
    manifest::{Exclude, Include, IncludedFrom, IncludedPack, Package, PackageInput},
    platform::{Platform, PlatformKind},
};

use crate::addon::ResolveAddon;

pub trait LockKey {
    fn line_node(&self) -> KdlNode;

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform>;

    fn line(&self) -> String {
        line_of(&self.line_node())
    }

    fn lock_key(&self, platforms: &[Platform]) -> String {
        key_of(&self.line_node(), &self.asked_about(platforms))
    }
}

impl LockKey for Platform {
    fn line_node(&self) -> KdlNode {
        self.to_named_kdl()
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        match self.kind {
            PlatformKind::NeoForge | PlatformKind::Forge => {
                let minecraft = Platform::of_kind(platforms, PlatformKind::Minecraft);

                minecraft.cloned().into_iter().collect()
            }
            PlatformKind::Minecraft
            | PlatformKind::Bukkit
            | PlatformKind::Spigot
            | PlatformKind::Paper
            | PlatformKind::Purpur
            | PlatformKind::Folia
            | PlatformKind::Sponge
            | PlatformKind::Velocity
            | PlatformKind::BungeeCord
            | PlatformKind::Fabric
            | PlatformKind::Quilt => Vec::new(),
        }
    }
}

impl LockKey for AddonSource {
    fn line_node(&self) -> KdlNode {
        self.to_named_kdl()
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        self.platforms_asked_about(platforms)
    }
}

impl LockKey for PackageInput {
    fn line_node(&self) -> KdlNode {
        self.to_node()
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        self.source.asked_about(platforms)
    }
}

impl LockKey for Include {
    fn line_node(&self) -> KdlNode {
        let whole = IncludedPack {
            excludes: Vec::new(),
            ..self.pack().clone()
        };

        self.kind().holding(whole).to_named_kdl()
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        match &self.pack().from {
            IncludedFrom::Use(source) => source.asked_about(platforms),
            IncludedFrom::Location(_) => Vec::new(),
        }
    }
}

impl LockKey for Exclude {
    fn line_node(&self) -> KdlNode {
        self.to_named_kdl()
    }

    fn asked_about(&self, _platforms: &[Platform]) -> Vec<Platform> {
        Vec::new()
    }
}

impl LockKey for Package {
    fn line_node(&self) -> KdlNode {
        let unmarked = Self {
            meta: AddonMeta::default(),
            ..self.clone()
        };

        unmarked.to_named_kdl()
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        let mut asked_about: Vec<Platform> = Vec::new();
        for input in &self.inputs {
            for platform in input.value.source.asked_about(platforms) {
                match asked_about
                    .iter_mut()
                    .find(|held| held.kind == platform.kind)
                {
                    Some(held) => {
                        held.version = held.version.take().or(platform.version);
                        held.build = held.build.take().or(platform.build);
                    }
                    None => asked_about.push(platform),
                }
            }
        }

        asked_about
    }
}
