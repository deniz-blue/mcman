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

pub fn find(request: &FindRequest) -> Vec<Found> {
    let wanted = request.text.trim().to_lowercase();
    let in_pack = |name: &str| request.header.loaders.iter().any(|loader| loader == name);

    let installed = |title: &str, candidate| {
        vec![Found::new(title, Then::Add(candidate))
            .described("set up by its installer for this Minecraft version")]
    };

    match request.source {
        SourceKind::Fabric => {
            return vec![
                Found::new("Fabric server", Then::Add(Candidate::FabricLoader))
                    .described("the launcher jar for this Minecraft version"),
            ];
        }
        SourceKind::NeoForge => return installed("NeoForge server", Candidate::NeoForgeServer),
        SourceKind::Forge => return installed("Forge server", Candidate::ForgeServer),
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
