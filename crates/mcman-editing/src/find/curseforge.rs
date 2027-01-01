use mcman_api::curseforge::{CurseForgeClient, CurseForgeSearch};
use mcman_model::addons::{curseforge::CurseForgeAddon, AddonSource};
use mcman_types::ModLoader;
use miette::{miette, IntoDiagnostic, Result};

use crate::find::{FindRequest, NextStep, SearchResult, RESULTS};
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::{addon::curseforge::class_of, context::AppContext};

pub(crate) fn loader_type(loaders: &[String]) -> Option<ModLoader> {
    loaders.iter().find_map(|loader| loader.parse().ok())
}

pub(crate) fn client(ctx: &AppContext) -> Result<CurseForgeClient> {
    ctx.curseforge().ok_or_else(|| {
        miette!(
            "CurseForge needs an API key: set curseforge_api_key in mcman's config.toml, or CURSEFORGE_API_KEY"
        )
    })
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = client(ctx)?;
    let (slug, file) = match &written {
        Some(AddonSource::CurseForge(CurseForgeAddon {
            project: slug,
            version: file,
            ..
        })) => (Some(slug.as_str()), file.clone()),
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
        game_version: request.header.minecraft().filter(|_| slug.is_none()),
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
            let addon = AddonSource::CurseForge(CurseForgeAddon {
                project: hit.slug,
                version: file.clone(),
                channel: None,
            });

            SearchResult {
                downloads: Some(hit.download_count as u64),
                ..SearchResult::new(hit.name, NextStep::Add(addon))
                    .with_description(hit.summary)
                    .with_icon(logo)
            }
        })
        .collect())
}
