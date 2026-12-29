use crate::{addons::AddonSource, satisfies::Satisfies};

impl Satisfies for AddonSource {
    fn satisfies(&self, request: &Self) -> bool {
        match (self, request) {
            (Self::Modrinth(pinned), Self::Modrinth(request)) => pinned.satisfies(request),
            (Self::Download(pinned), Self::Download(request)) => pinned.satisfies(request),
            (Self::Jenkins(pinned), Self::Jenkins(request)) => pinned.satisfies(request),
            (Self::BuildTools(pinned), Self::BuildTools(request)) => pinned.satisfies(request),
            (Self::PaperMc(pinned), Self::PaperMc(request)) => pinned.satisfies(request),
            (Self::Fabric(pinned), Self::Fabric(request)) => pinned.satisfies(request),
            (Self::NeoForge(pinned), Self::NeoForge(request)) => pinned.satisfies(request),
            (Self::Forge(pinned), Self::Forge(request)) => pinned.satisfies(request),
            (Self::Hangar(pinned), Self::Hangar(request)) => pinned.satisfies(request),
            (Self::Spigot(pinned), Self::Spigot(request)) => pinned.satisfies(request),
            (Self::GitHub(pinned), Self::GitHub(request)) => pinned.satisfies(request),
            (Self::Maven(pinned), Self::Maven(request)) => pinned.satisfies(request),
            (Self::CurseForge(pinned), Self::CurseForge(request)) => pinned.satisfies(request),
            (Self::File(pinned), Self::File(request)) => pinned.satisfies(request),
            (Self::Folder(pinned), Self::Folder(request)) => pinned.satisfies(request),
            (Self::Git(pinned), Self::Git(request)) => pinned.satisfies(request),
            _ => false,
        }
    }
}
