use mcman_api::curseforge::{CurseForgeClass, CurseForgeClient, CurseForgeSearch};
use mcman_model::addons::{curseforge::CurseForgeAddon, AddonSource};
use mcman_types::ModLoader;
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

fn class_of(kind: ProjectKind) -> CurseForgeClass {
    match kind {
        ProjectKind::Mod => CurseForgeClass::Mods,
        ProjectKind::Plugin => CurseForgeClass::BukkitPlugins,
        ProjectKind::ResourcePack => CurseForgeClass::ResourcePacks,
        ProjectKind::Shader => CurseForgeClass::ShaderPacks,
        ProjectKind::DataPack => CurseForgeClass::DataPacks,
    }
}

pub(in crate::editing) fn loader_type(loaders: &[String]) -> Option<ModLoader> {
    loaders.iter().find_map(|loader| loader.parse().ok())
}

pub(in crate::editing) fn client(ctx: &AppContext) -> Result<CurseForgeClient> {
    ctx.curseforge().ok_or_else(|| {
        miette!(
            "CurseForge needs an API key: set curseforge_api_key in mcman's config.toml, or CURSEFORGE_API_KEY"
        )
    })
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<SearchResult>> {
    let client = client(ctx)?;
    let (slug, file) = match &link {
        Some(Link::CurseForge { slug, file }) => (Some(slug.as_str()), file.clone()),
        _ => (None, None),
    };
    let kind = request
        .kind
        .unwrap_or_else(|| ProjectKind::in_folder("", &request.header.loaders));
    let search = CurseForgeSearch {
        text: match slug {
            Some(_) => "",
            None => request.text.trim(),
        },
        slug,
        class_id: class_of(kind),
        game_version: request
            .header
            .minecraft
            .as_deref()
            .filter(|_| slug.is_none()),
        mod_loader_type: match kind {
            ProjectKind::Mod if slug.is_none() => loader_type(&request.header.loaders),
            _ => None,
        },
    };
    let hits = client.search(&search, RESULTS).await.into_diagnostic()?;

    Ok(hits
        .into_iter()
        .map(|hit| {
            let logo = hit.icon_url().map(str::to_owned);
            let candidate = Candidate {
                listed_title: Some(hit.name.clone()),
                curseforge_project_id: Some(hit.id),
                ..Candidate::from(AddonSource::CurseForge(CurseForgeAddon {
                    project: hit.slug,
                    version: file.clone(),
                    channel: None,
                }))
            };

            SearchResult {
                downloads: Some(hit.download_count as u64),
                ..SearchResult::new(hit.name, NextStep::Add(candidate))
                    .with_description(hit.summary)
                    .with_icon(logo)
            }
        })
        .collect())
}
