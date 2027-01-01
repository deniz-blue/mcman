use mcman_kdl::{KdlNamedNode, KdlNode};
use mcman_model::{
    addons::AddonSource,
    lockfile::{key_of, line_of},
    manifest::{EntryNodeKind, Include, IncludedFrom, Package},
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

impl LockKey for Include {
    fn line_node(&self) -> KdlNode {
        self.to_named_kdl()
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        match self.pack().from {
            IncludedFrom::Use(_) => platforms.to_vec(),
            IncludedFrom::Location(_) => Vec::new(),
        }
    }
}

impl LockKey for Package {
    fn line_node(&self) -> KdlNode {
        let mut node = KdlNode::new(EntryNodeKind::Package.node_name());
        node.push(self.name.as_str());
        node.push(("declared", self.content_hash()));

        node
    }

    fn asked_about(&self, platforms: &[Platform]) -> Vec<Platform> {
        platforms.to_vec()
    }
}
