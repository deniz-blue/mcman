use mcman_api::modrinth::{ModrinthProjectId, ModrinthProjectType, ModrinthSearch};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    find::{FindRequest, NextStep, SearchResult, RESULTS},
    providers::PublishedProject,
};
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::context::AppContext;

fn add_project(slug: String, version: Option<String>) -> NextStep {
    NextStep::Add(AddonSource::Modrinth(ModrinthAddon::new(slug, version)))
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = ctx.modrinth();

    if let Some(AddonSource::Modrinth(ModrinthAddon {
        id: project,
        version,
        ..
    })) = written
    {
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
            add_project(found.slug, version),
        )
        .with_description(found.description)
        .with_note(note)
        .with_icon(found.icon_url)]);
    }

    let hits = client.search(&search_of(request)).await.into_diagnostic()?;

    Ok(hits
        .into_iter()
        .map(|hit| {
            let project = PublishedProject {
                title: hit.title,
                summary: hit.description,
                icon: hit.icon_url,
                downloads: Some(hit.downloads),
                ..PublishedProject::default()
            };

            SearchResult::of(project, add_project(hit.slug, None))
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
        game_versions: header.minecraft().map(str::to_owned).into_iter().collect(),
        limit: RESULTS,
    }
}
