pub(super) mod curseforge;
pub(super) mod github;
pub(super) mod hangar;
pub(super) mod modrinth;
pub(super) mod spigot;

use mcman_edit::ReleaseFile;
use mcman_model::project_kind::ProjectKind;
use miette::{miette, Result};

use crate::{addable::kind_label, describe::Support, releases::DatedRelease};
use mcman_model::addons::AddonKind;
use mcman_resolve::context::AppContext;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    pub source: AddonKind,
    pub project: String,
    pub kind: ProjectKind,
    pub loaders: Vec<String>,
    pub minecraft: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectPage {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub authors: Vec<String>,
    pub icon: Option<String>,
    pub downloads: Option<u64>,
    pub follows: Option<u64>,
    pub categories: Vec<String>,
    pub client: Option<Support>,
    pub server: Option<Support>,
    pub licence: Option<Licence>,
    pub links: Vec<PageLink>,
    pub body: String,
    pub relative_links_from: Option<String>,
    pub relative_pictures_from: Option<String>,
    pub gallery: Vec<Picture>,
    pub releases: Vec<PageRelease>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Licence {
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLink {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub url: String,
    pub full_size_url: String,
    pub title: String,
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRelease {
    pub dated: DatedRelease,
    pub changelog: String,
    pub dependencies: Vec<ProjectDependency>,
    pub minecraft: Vec<String>,
    pub loaders: Vec<String>,
    pub other_files: Vec<ReleaseFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDependency {
    pub project: String,
    pub title: String,
    pub need: Need,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Required,
    Optional,
    Incompatible,
    Included,
}

pub async fn load(ctx: &AppContext, request: &PageRequest) -> Result<ProjectPage> {
    match request.source {
        AddonKind::Modrinth => modrinth::project_page(ctx, request).await,
        AddonKind::CurseForge => curseforge::project_page(ctx, request).await,
        AddonKind::Hangar => hangar::project_page(ctx, request).await,
        AddonKind::Spigot => spigot::project_page(ctx, request).await,
        AddonKind::GitHub => github::project_page(ctx, request).await,
        source => Err(miette!("there is no page for {}", kind_label(source))),
    }
}

pub const KINDS_WITH_A_PROJECT_PAGE: [AddonKind; 5] = [
    AddonKind::Modrinth,
    AddonKind::CurseForge,
    AddonKind::Hangar,
    AddonKind::Spigot,
    AddonKind::GitHub,
];
