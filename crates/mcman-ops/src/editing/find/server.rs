use mcman_model::addons::install::InstallKind;

use crate::editing::{
    find::{FindRequest, Found, Then},
    Candidate, SourceKind,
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

fn server_and_client(loader: fn(InstallKind) -> Candidate, descriptions: [&str; 2]) -> Vec<Found> {
    InstallKind::ALL
        .into_iter()
        .zip(descriptions)
        .map(|(install, description)| {
            let candidate = loader(install);

            Found::new(candidate.title(), Then::Add(candidate)).described(description)
        })
        .collect()
}

pub fn find(request: &FindRequest) -> Vec<Found> {
    let wanted = request.text.trim().to_lowercase();
    let in_pack = |name: &str| request.header.loaders.iter().any(|loader| loader == name);

    match request.source {
        SourceKind::Fabric => {
            return server_and_client(
                Candidate::Fabric,
                [
                    "the launcher jar for this Minecraft version",
                    "Fabric in a launcher's game folder",
                ],
            );
        }
        SourceKind::NeoForge => {
            return server_and_client(Candidate::NeoForge, BY_INSTALLER);
        }
        SourceKind::Forge => return server_and_client(Candidate::Forge, BY_INSTALLER),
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
            let candidate = Candidate::PaperMc {
                project: name.to_owned(),
            };

            Found::new(name, Then::Add(candidate)).described(what)
        })
        .collect()
}
