use mcman_api::modrinth::{ModrinthProjectId, ModrinthSearch};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::{FindRequest, Found, Then, RESULTS},
        Candidate, Link, ProjectKind,
    },
};

fn candidate(project: String, slug: String, version: Option<String>) -> Then {
    Then::Add(Candidate::Modrinth {
        project,
        slug,
        version,
    })
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<Found>> {
    let client = ctx.modrinth();

    if let Some(Link::Modrinth { project, version }) = link {
        let id = ModrinthProjectId(project.clone());
        let found = ctx
            .modrinth_projects
            .project(&client, &id)
            .await
            .into_diagnostic()?
            .ok_or_else(|| miette!("Modrinth has no project `{project}`"))?;
        let note = version.clone().unwrap_or_default();

        return Ok(vec![Found::new(
            found.title,
            candidate(found.id.to_string(), found.slug, version),
        )
        .described(found.description)
        .noted(note)
        .pictured(found.icon_url)]);
    }

    let hits = client.search(&search_of(request)).await.into_diagnostic()?;

    Ok(hits
        .into_iter()
        .map(|hit| Found {
            downloads: Some(hit.downloads),
            ..Found::new(hit.title, candidate(hit.project_id.0, hit.slug, None))
                .described(hit.description)
                .pictured(hit.icon_url)
        })
        .collect())
}

fn search_of(request: &FindRequest) -> ModrinthSearch {
    let (kind, header) = (request.kind, &request.header);
    let project_type = match kind {
        ProjectKind::DataPack => ProjectKind::Mod.name(),
        kind => kind.name(),
    };
    let loaders = match kind {
        ProjectKind::Mod | ProjectKind::Plugin | ProjectKind::DataPack => {
            kind.loaders(&header.loaders)
        }
        ProjectKind::ResourcePack | ProjectKind::Shader => Vec::new(),
    };

    ModrinthSearch {
        text: request.text.trim().to_owned(),
        project_type: project_type.to_owned(),
        loaders,
        game_versions: header.minecraft.clone().into_iter().collect(),
        limit: RESULTS,
    }
}
