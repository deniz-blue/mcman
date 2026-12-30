mod curseforge;
mod github;
mod hangar;
mod modrinth;
mod spigot;
mod written;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use async_trait::async_trait;
use futures::{stream, StreamExt};
use mcman_model::{
    addons::{AddonKind, AddonSource},
    match_addon_source,
};
use miette::Result;
use url::Url;

use crate::releases::ListedChannel;
use mcman_resolve::context::{AppContext, CONCURRENCY};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Required,
    Optional,
    Unsupported,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddonInfo {
    pub title: String,
    pub summary: Option<String>,
    pub icon: Option<String>,
    pub downloads: Option<u64>,
    pub page: Option<Url>,
    pub client: Option<Support>,
    pub server: Option<Support>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddonVersionInfo {
    pub name: String,
    pub channel: Option<ListedChannel>,
    pub published: Option<String>,
    pub changelog: Option<String>,
    pub page: Option<Url>,
}

#[async_trait]
pub trait DescribeAddon: Send + Sync {
    async fn info(&self, ctx: &AppContext) -> Result<AddonInfo>;

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<AddonVersionInfo>>;

    fn offline_page(&self) -> Option<Url> {
        None
    }

    fn offline_version_page(&self) -> Option<Url> {
        None
    }
}

pub fn describer(addon: &AddonSource) -> &dyn DescribeAddon {
    match_addon_source!(addon, addon => addon)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DescriptionKey {
    pub kind: AddonKind,
    pub name: String,
    pub page: Option<Url>,
}

impl DescriptionKey {
    pub fn of(addon: &AddonSource) -> Self {
        Self {
            kind: addon.kind(),
            name: addon.name(),
            page: describer(addon).offline_page(),
        }
    }
}

pub fn may_be_looked_up_unasked(ctx: &AppContext, kind: AddonKind) -> bool {
    // GitHub allows sixty requests an hour without a token.
    kind != AddonKind::GitHub || ctx.credentials.github_token.is_some()
}

pub type Descriptions = HashMap<DescriptionKey, Option<Arc<AddonInfo>>>;

pub async fn all(ctx: &AppContext, addons: &[AddonSource]) -> Descriptions {
    let wanted: HashMap<DescriptionKey, &AddonSource> = addons
        .iter()
        .map(|addon| (DescriptionKey::of(addon), addon))
        .collect();

    let unreachable = cache_projects_and_list_unreachable(ctx, wanted.values().copied()).await;
    let asked: Vec<_> = wanted
        .into_iter()
        .map(|(key, addon)| {
            let is_reachable = !unreachable.contains(&addon.kind());

            async move {
                let info = if is_reachable {
                    describer(addon).info(ctx).await.ok().map(Arc::new)
                } else {
                    None
                };

                (key, info)
            }
        })
        .collect();

    stream::iter(asked)
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await
}

async fn cache_projects_and_list_unreachable<'a>(
    ctx: &AppContext,
    addons: impl Iterator<Item = &'a AddonSource>,
) -> HashSet<AddonKind> {
    let mut on_modrinth = Vec::new();
    let mut on_curseforge = Vec::new();
    for addon in addons {
        if let AddonSource::Modrinth(addon) = addon {
            on_modrinth.push(addon);
        } else if let AddonSource::CurseForge(addon) = addon {
            on_curseforge.push(addon);
        }
    }

    let mut unreachable = HashSet::new();
    if !on_modrinth.is_empty() && modrinth::cache_projects(ctx, &on_modrinth).await.is_err() {
        unreachable.insert(AddonKind::Modrinth);
    }
    if !on_curseforge.is_empty()
        && curseforge::cache_projects(ctx, &on_curseforge)
            .await
            .is_err()
    {
        unreachable.insert(AddonKind::CurseForge);
    }

    unreachable
}

pub async fn describe_rows(ctx: &AppContext, addons: &[AddonSource]) -> Descriptions {
    let allowed: Vec<AddonSource> = addons
        .iter()
        .filter(|addon| may_be_looked_up_unasked(ctx, addon.kind()))
        .cloned()
        .collect();

    all(ctx, &allowed).await
}
