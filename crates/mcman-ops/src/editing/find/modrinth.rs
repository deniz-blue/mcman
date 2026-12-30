use mcman_api::modrinth::{ModrinthProjectId, ModrinthProjectType, ModrinthSearch};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        candidate::Candidate,
        find::{FindRequest, NextStep, SearchResult, RESULTS},
        link::Link,
    },
};
use mcman_model::project_kind::ProjectKind;

fn add_project(project: String, slug: String, version: Option<String>) -> NextStep {
    NextStep::Add(Candidate {
        slug: Some(slug),
        ..Candidate::from(AddonSource::Modrinth(ModrinthAddon {
            id: project,
            version,
            channel: None,
            loader: None,
            files: Vec::new(),
        }))
    })
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<SearchResult>> {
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

        return Ok(vec![SearchResult::new(
            found.title,
            add_project(found.id.to_string(), found.slug, version),
        )
        .with_description(found.description)
        .with_note(note)
        .with_icon(found.icon_url)]);
    }

    let hits = client.search(&search_of(request)).await.into_diagnostic()?;

    Ok(hits
        .into_iter()
        .map(|hit| SearchResult {
            downloads: Some(hit.downloads),
            ..SearchResult::new(hit.title, add_project(hit.project_id.0, hit.slug, None))
                .with_description(hit.description)
                .with_icon(hit.icon_url)
        })
        .collect())
}

fn search_of(request: &FindRequest) -> ModrinthSearch {
    let header = &request.header;
    let project_type = request.kind.map(|kind| match kind {
        ProjectKind::Mod | ProjectKind::DataPack => ModrinthProjectType::Mod,
        ProjectKind::Plugin => ModrinthProjectType::Plugin,
        ProjectKind::ResourcePack => ModrinthProjectType::ResourcePack,
        ProjectKind::Shader => ModrinthProjectType::Shader,
    });
    let loaders = match request.kind {
        Some(ProjectKind::ResourcePack | ProjectKind::Shader) => Vec::new(),
        Some(kind) => kind.loaders(&header.loaders),
        None => header.loaders.clone(),
    };

    ModrinthSearch {
        text: request.text.trim().to_owned(),
        project_type,
        loaders,
        game_versions: header.minecraft.clone().into_iter().collect(),
        limit: RESULTS,
    }
}
