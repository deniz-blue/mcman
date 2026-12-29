use glob::Pattern;

use crate::{
    addons::{
        buildtools::BuildToolsAddon, curseforge::CurseForgeAddon, download::DownloadAddon,
        fabric::FabricAddon, forge::ForgeAddon, github::GitHubAddon, hangar::HangarAddon,
        jenkins::JenkinsAddon, maven::MavenAddon, modrinth::ModrinthAddon, neoforge::NeoForgeAddon,
        papermc::PaperMcAddon, spigot::SpigotAddon, AddonSource,
    },
    satisfies::{exact_version, is_none_or_eq, Satisfies},
};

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
            (Self::File(pinned), Self::File(request)) => pinned == request,
            (Self::Folder(pinned), Self::Folder(request)) => pinned == request,
            (Self::Git(pinned), Self::Git(request)) => pinned == request,
            _ => false,
        }
    }
}

impl Satisfies for DownloadAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.url == request.url
            && self.path == request.path
            && is_none_or_eq(request.checksums.as_ref(), self.checksums.as_ref())
            && is_none_or_eq(request.size.as_ref(), self.size.as_ref())
    }
}

impl Satisfies for ModrinthAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.id == request.id
            && self.loader == request.loader
            && self.files == request.files
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}

impl Satisfies for JenkinsAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.url == request.url
            && self.job == request.job
            && is_none_or_eq(
                exact_version(request.build.as_deref()),
                self.build.as_deref(),
            )
            && is_none_or_match(request.artifact.as_deref(), self.artifact.as_deref())
    }
}

impl Satisfies for BuildToolsAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.software == request.software
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
            && is_none_or_eq(
                exact_version(request.build.as_deref()),
                self.build.as_deref(),
            )
    }
}

impl Satisfies for PaperMcAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.project == request.project
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
            && is_none_or_eq(
                exact_version(request.build.as_deref()),
                self.build.as_deref(),
            )
    }
}

impl Satisfies for FabricAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.install == request.install
            && is_none_or_eq(
                exact_version(request.loader.as_deref()),
                self.loader.as_deref(),
            )
            && is_none_or_eq(
                exact_version(request.installer.as_deref()),
                self.installer.as_deref(),
            )
    }
}

impl Satisfies for NeoForgeAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.install == request.install
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}

impl Satisfies for ForgeAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.install == request.install
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}

impl Satisfies for HangarAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.project == request.project
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}

impl Satisfies for SpigotAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.resource == request.resource
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}

impl Satisfies for GitHubAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.repository == request.repository
            && is_none_or_eq(exact_version(request.tag.as_deref()), self.tag.as_deref())
            && is_none_or_match(request.asset.as_deref(), self.asset.as_deref())
    }
}

fn is_none_or_match(pattern: Option<&str>, name: Option<&str>) -> bool {
    pattern.is_none_or(|pattern| {
        name.is_some_and(|name| Pattern::new(pattern).is_ok_and(|glob| glob.matches(name)))
    })
}

impl Satisfies for MavenAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.group == request.group
            && self.artifact == request.artifact
            && self.repository == request.repository
            && self.classifier == request.classifier
            && self.extension == request.extension
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}

impl Satisfies for CurseForgeAddon {
    fn satisfies(&self, request: &Self) -> bool {
        self.project == request.project
            && is_none_or_eq(
                exact_version(request.version.as_deref()),
                self.version.as_deref(),
            )
    }
}
