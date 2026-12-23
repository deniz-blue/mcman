use mcman_api::curseforge::{CurseForgeClient, CurseForgeSearch, MODS_CLASS};
use miette::{miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        find::{FindRequest, Found, Then, RESULTS},
        Candidate, Link, ProjectKind,
    },
};

fn class_of(kind: ProjectKind) -> u64 {
    match kind {
        ProjectKind::Mod => MODS_CLASS,
        ProjectKind::Plugin => 5,
        ProjectKind::ResourcePack => 12,
        ProjectKind::Shader => 6552,
        ProjectKind::DataPack => 6945,
    }
}

pub(in crate::editing) fn loader_type(loaders: &[String]) -> Option<u8> {
    loaders.iter().find_map(|loader| match loader.as_str() {
        "forge" => Some(1),
        "quilt" => Some(5),
        "fabric" => Some(4),
        "neoforge" => Some(6),
        _ => None,
    })
}

pub(in crate::editing) fn client(ctx: &AppContext) -> Result<CurseForgeClient> {
    let key = ctx.credentials.curseforge_api_key.as_ref().ok_or_else(|| {
        miette!(
            "CurseForge needs an API key: set curseforge_api_key in mcman's config.toml, or CURSEFORGE_API_KEY"
        )
    })?;

    Ok(CurseForgeClient::with_base_url(
        ctx.http.clone(),
        &ctx.api_urls.curseforge,
        key,
    ))
}

pub async fn find(
    ctx: &AppContext,
    request: &FindRequest,
    link: Option<Link>,
) -> Result<Vec<Found>> {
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
            let candidate = Candidate::CurseForge {
                project_id: hit.id,
                slug: hit.slug,
                title: hit.name.clone(),
                file: file.clone(),
            };

            let logo = hit.logo.map(|logo| logo.thumbnail_url.unwrap_or(logo.url));

            Found {
                downloads: Some(hit.download_count as u64),
                ..Found::new(hit.name, Then::Add(candidate))
                    .described(hit.summary)
                    .pictured(logo)
            }
        })
        .collect())
}
