use mcman_api::hangar::{HangarPlatform, HangarProject};
use mcman_model::addons::{hangar::HangarAddon, AddonSource};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        candidate::Candidate,
        find::{FindRequest, NextStep, SearchResult, RESULTS},
        link::Link,
    },
};

pub(in crate::editing) fn platform_of(loaders: &[String]) -> HangarPlatform {
    let has = |name: &str| loaders.iter().any(|loader| loader == name);

    match () {
        () if has("velocity") => HangarPlatform::Velocity,
        () if has("bungeecord") || has("waterfall") => HangarPlatform::Waterfall,
        () => HangarPlatform::Paper,
    }
}

fn found_project(project: HangarProject, version: Option<String>) -> SearchResult {
    let candidate = Candidate::from(AddonSource::Hangar(HangarAddon {
        project: project.namespace.slug,
        version: version.clone(),
    }));

    SearchResult {
        downloads: Some(project.stats.downloads),
        icon: project.avatar_url,
        ..SearchResult::new(project.name, NextStep::Add(candidate))
            .with_description(project.description)
            .with_note(version.unwrap_or_default())
    }
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<SearchResult>> {
    let client = ctx.hangar();

    if let Some(Link::Hangar { project, version }) = link {
        let named = client
            .project(&project)
            .await
            .into_diagnostic()?
            .ok_or_else(|| miette!("Hangar has no project `{project}`"))?;

        return Ok(vec![found_project(named, version)]);
    }

    let platform = platform_of(&request.header.loaders);
    let minecraft = request
        .header
        .minecraft
        .as_deref()
        .filter(|_| platform == HangarPlatform::Paper);
    let projects = client
        .search(request.text.trim(), platform, minecraft, RESULTS)
        .await
        .into_diagnostic()?;

    Ok(projects
        .into_iter()
        .map(|project| found_project(project, None))
        .collect())
}
