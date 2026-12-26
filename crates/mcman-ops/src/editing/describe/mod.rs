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
use mcman_model::addons::{AddonKind, AddonSource};
use miette::Result;
use url::Url;

use crate::context::{AppContext, CONCURRENCY};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Required,
    Optional,
    Unsupported,
}

pub trait AddonInfo: Send + Sync {
    fn title(&self) -> String;

    fn summary(&self) -> Option<&str> {
        None
    }

    fn icon(&self) -> Option<&str> {
        None
    }

    fn downloads(&self) -> Option<u64> {
        None
    }

    fn page(&self) -> Option<Url> {
        None
    }

    fn client(&self) -> Option<Support> {
        None
    }

    fn server(&self) -> Option<Support> {
        None
    }
}

pub trait AddonVersionInfo: Send + Sync {
    fn name(&self) -> String;

    fn channel(&self) -> Option<&str> {
        None
    }

    fn published(&self) -> Option<&str> {
        None
    }

    fn changelog(&self) -> Option<&str> {
        None
    }

    fn page(&self) -> Option<Url> {
        None
    }
}

#[async_trait]
pub trait DescribeAddon: Send + Sync {
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>>;

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>>;

    fn offline_page(&self) -> Option<Url> {
        None
    }

    fn offline_version_page(&self) -> Option<Url> {
        None
    }

    async fn include_in_next_fetch(&self, _ctx: &AppContext) {}

    async fn fetch_included(&self, _ctx: &AppContext) -> Result<()> {
        Ok(())
    }
}

fn describer(addon: &AddonSource) -> &dyn DescribeAddon {
    match addon {
        AddonSource::Modrinth(addon) => addon,
        AddonSource::PaperMc(addon) => addon,
        AddonSource::FabricLoader(addon) => addon,
        AddonSource::NeoForgeServer(addon) => addon,
        AddonSource::ForgeServer(addon) => addon,
        AddonSource::Hangar(addon) => addon,
        AddonSource::Spigot(addon) => addon,
        AddonSource::CurseForge(addon) => addon,
        AddonSource::GitHub(addon) => addon,
        AddonSource::Maven(addon) => addon,
        AddonSource::Download(addon) => addon,
        AddonSource::Jenkins(addon) => addon,
        AddonSource::BuildTools(addon) => addon,
        AddonSource::File(addon) => addon,
        AddonSource::Folder(addon) => addon,
        AddonSource::Git(addon) => addon,
    }
}

#[async_trait]
impl DescribeAddon for AddonSource {
    async fn info(&self, ctx: &AppContext) -> Result<Box<dyn AddonInfo>> {
        describer(self).info(ctx).await
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<Box<dyn AddonVersionInfo>>> {
        describer(self).version_info(ctx).await
    }

    fn offline_page(&self) -> Option<Url> {
        describer(self).offline_page()
    }

    fn offline_version_page(&self) -> Option<Url> {
        describer(self).offline_version_page()
    }

    async fn include_in_next_fetch(&self, ctx: &AppContext) {
        describer(self).include_in_next_fetch(ctx).await;
    }

    async fn fetch_included(&self, ctx: &AppContext) -> Result<()> {
        describer(self).fetch_included(ctx).await
    }
}

pub type AddonKey = (AddonKind, String, Option<Url>);

pub fn may_be_looked_up_unasked(ctx: &AppContext, kind: AddonKind) -> bool {
    // GitHub allows sixty requests an hour without a token.
    kind != AddonKind::GitHub || ctx.credentials.github_token.is_some()
}

pub type Descriptions = HashMap<AddonKey, Option<Arc<dyn AddonInfo>>>;

pub fn key_of(addon: &AddonSource) -> AddonKey {
    (addon.kind(), addon.name(), addon.offline_page())
}

pub async fn describe(ctx: &AppContext, addons: &[AddonSource]) -> Descriptions {
    let wanted: HashMap<AddonKey, &AddonSource> =
        addons.iter().map(|addon| (key_of(addon), addon)).collect();

    for addon in wanted.values() {
        addon.include_in_next_fetch(ctx).await;
    }
    let one_of_each_kind: HashMap<AddonKind, &AddonSource> = wanted
        .values()
        .map(|addon| (addon.kind(), *addon))
        .collect();
    let mut unreachable = HashSet::new();

    for (kind, addon) in one_of_each_kind {
        if addon.fetch_included(ctx).await.is_err() {
            unreachable.insert(kind);
        }
    }
    let asked: Vec<_> = wanted
        .into_iter()
        .map(|(key, addon)| {
            let is_reachable = !unreachable.contains(&addon.kind());

            async move {
                let info = match is_reachable {
                    true => addon.info(ctx).await.ok().map(Arc::from),
                    false => None,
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

pub async fn describe_rows(ctx: &AppContext, addons: &[AddonSource]) -> Descriptions {
    let allowed: Vec<AddonSource> = addons
        .iter()
        .filter(|addon| may_be_looked_up_unasked(ctx, addon.kind()))
        .cloned()
        .collect();

    describe(ctx, &allowed).await
}
