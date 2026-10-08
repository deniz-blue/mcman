use crate::{
    platform::{
        bukkit::BukkitPlatform, bungeecord::BungeeCordPlatform, fabric::FabricPlatform,
        folia::FoliaPlatform, forge::ForgePlatform, minecraft::MinecraftPlatform,
        neoforge::NeoForgePlatform, paper::PaperPlatform, purpur::PurpurPlatform,
        quilt::QuiltPlatform, spigot::SpigotPlatform, sponge::SpongePlatform,
        velocity::VelocityPlatform, Platform,
    },
    resolve::{
        satisfies::{is_none_or_eq, unless_latest},
        Satisfies,
    },
};

impl Satisfies for Platform {
    fn satisfies(&self, request: &Self) -> bool {
        match (self, request) {
            (Self::Minecraft(pinned), Self::Minecraft(request)) => pinned.satisfies(request),
            (Self::Bukkit(pinned), Self::Bukkit(request)) => pinned.satisfies(request),
            (Self::Spigot(pinned), Self::Spigot(request)) => pinned.satisfies(request),
            (Self::Paper(pinned), Self::Paper(request)) => pinned.satisfies(request),
            (Self::Purpur(pinned), Self::Purpur(request)) => pinned.satisfies(request),
            (Self::Folia(pinned), Self::Folia(request)) => pinned.satisfies(request),
            (Self::Sponge(pinned), Self::Sponge(request)) => pinned.satisfies(request),
            (Self::Velocity(pinned), Self::Velocity(request)) => pinned.satisfies(request),
            (Self::BungeeCord(pinned), Self::BungeeCord(request)) => pinned.satisfies(request),
            (Self::Fabric(pinned), Self::Fabric(request)) => pinned.satisfies(request),
            (Self::Quilt(pinned), Self::Quilt(request)) => pinned.satisfies(request),
            (Self::NeoForge(pinned), Self::NeoForge(request)) => pinned.satisfies(request),
            (Self::Forge(pinned), Self::Forge(request)) => pinned.satisfies(request),
            _ => false,
        }
    }
}

impl Satisfies for MinecraftPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.version), self.version.as_ref())
    }
}

impl Satisfies for BukkitPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for SpigotPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for PaperPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for PurpurPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for FoliaPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for SpongePlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.api), self.api.as_ref())
    }
}

impl Satisfies for VelocityPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.version), self.version.as_ref())
            && is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for BungeeCordPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.version), self.version.as_ref())
            && is_none_or_eq(unless_latest(&request.build), self.build.as_ref())
    }
}

impl Satisfies for FabricPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.loader), self.loader.as_ref())
    }
}

impl Satisfies for QuiltPlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.loader), self.loader.as_ref())
    }
}

impl Satisfies for NeoForgePlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.loader), self.loader.as_ref())
    }
}

impl Satisfies for ForgePlatform {
    fn satisfies(&self, request: &Self) -> bool {
        is_none_or_eq(unless_latest(&request.loader), self.loader.as_ref())
    }
}
