use mcman_model::addons::{
    fabric::FabricAddon, forge::ForgeAddon, install::InstallKind, neoforge::NeoForgeAddon,
    papermc::PaperMcAddon, AddonSource,
};

use crate::editing::{
    candidate::Candidate,
    find::{FindRequest, NextStep, SearchResult},
    source_kind::SourceKind,
};

const PAPERMC_PROJECTS: [(&str, &str); 4] = [
    ("paper", "plugin server"),
    ("folia", "Paper with regions on several threads"),
    ("velocity", "proxy"),
    ("waterfall", "proxy, no longer developed"),
];

const BY_INSTALLER: [&str; 2] = [
    "set up by its installer for this Minecraft version",
    "installed into a launcher's game folder by its installer",
];

fn server_and_client(
    loader: fn(InstallKind) -> AddonSource,
    descriptions: [&str; 2],
) -> Vec<SearchResult> {
    InstallKind::ALL
        .into_iter()
        .zip(descriptions)
        .map(|(install, description)| {
            let candidate = Candidate::from(loader(install));

            SearchResult::new(candidate.title(), NextStep::Add(candidate))
                .with_description(description)
        })
        .collect()
}

pub fn find(request: &FindRequest) -> Vec<SearchResult> {
    let wanted = request.text.trim().to_lowercase();
    let in_pack = |name: &str| request.header.loaders.iter().any(|loader| loader == name);

    match request.source {
        SourceKind::Fabric => {
            return server_and_client(
                |install| {
                    AddonSource::Fabric(FabricAddon {
                        install,
                        loader: None,
                        installer: None,
                    })
                },
                [
                    "the launcher jar for this Minecraft version",
                    "Fabric in a launcher's game folder",
                ],
            );
        }
        SourceKind::NeoForge => {
            return server_and_client(
                |install| {
                    AddonSource::NeoForge(NeoForgeAddon {
                        install,
                        version: None,
                    })
                },
                BY_INSTALLER,
            );
        }
        SourceKind::Forge => {
            return server_and_client(
                |install| {
                    AddonSource::Forge(ForgeAddon {
                        install,
                        version: None,
                    })
                },
                BY_INSTALLER,
            );
        }
        _ => {}
    }

    let mut projects: Vec<_> = PAPERMC_PROJECTS
        .into_iter()
        .filter(|(name, _)| name.contains(&wanted))
        .collect();
    projects.sort_by_key(|(name, _)| !in_pack(name));

    projects
        .into_iter()
        .map(|(name, what)| {
            let candidate = Candidate::from(AddonSource::PaperMc(PaperMcAddon {
                project: name.to_owned(),
                version: None,
                build: None,
                channel: None,
            }));

            SearchResult::new(name, NextStep::Add(candidate)).with_description(what)
        })
        .collect()
}
