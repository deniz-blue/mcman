use mcman_model::addons::{
    buildtools::{BuildToolsAddon, ServerSoftware},
    git::GitAddon,
    github::GitHubAddon,
    hangar::HangarAddon,
    maven::MavenAddon,
    AddonSource,
};
use mcman_types::Side;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AddonIdentity {
    Project {
        project: AddonSource,
        file: Option<String>,
    },
    File(String),
    Package(String),
    Bundled {
        pack: String,
        side: Side,
    },
}

impl AddonIdentity {
    pub(super) fn of_source(source: &AddonSource, file: &str) -> Self {
        let project = match source {
            AddonSource::Download(_) | AddonSource::File(_) | AddonSource::Folder(_) => {
                return Self::File(file.to_owned());
            }
            AddonSource::GitHub(addon) => AddonSource::GitHub(GitHubAddon {
                repository: addon.repository.to_lowercase(),
                tag: None,
                asset: None,
            }),
            AddonSource::Hangar(addon) => AddonSource::Hangar(HangarAddon {
                project: addon.project.to_lowercase(),
                version: None,
            }),
            AddonSource::Maven(addon) => AddonSource::Maven(MavenAddon {
                repository: None,
                version: None,
                extension: None,
                ..addon.clone()
            }),
            AddonSource::Git(addon) => AddonSource::Git(GitAddon {
                rev: None,
                ..addon.clone()
            }),
            AddonSource::BuildTools(_) => AddonSource::BuildTools(BuildToolsAddon {
                software: ServerSoftware::default(),
                version: None,
                build: None,
            }),
            AddonSource::Modrinth(_)
            | AddonSource::CurseForge(_)
            | AddonSource::Spigot(_)
            | AddonSource::Jenkins(_)
            | AddonSource::PaperMc(_)
            | AddonSource::Fabric(_)
            | AddonSource::NeoForge(_)
            | AddonSource::Forge(_) => source.project_only(),
        };
        let is_told_apart_by_file =
            matches!(source, AddonSource::GitHub(_) | AddonSource::Jenkins(_));

        Self::Project {
            project,
            file: is_told_apart_by_file.then(|| file.to_owned()),
        }
    }
}
