pub(super) mod curseforge;
pub(super) mod github;
pub(super) mod modrinth;
pub(super) mod spigot;

use mcman_model::project_kind::ProjectKind;
use miette::{miette, Result};

use crate::{
    addable::kind_label,
    providers::{hangar, PublishedProject, PublishedRelease},
};
use mcman_model::addons::AddonKind;
use mcman_model::addons::AddonSource;
use mcman_resolve::context::AppContext;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    pub source: AddonSource,
    pub kind: ProjectKind,
    pub written_loader: Option<String>,
    pub loaders: Vec<String>,
    pub minecraft: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectPage {
    pub project: PublishedProject,
    pub body: String,
    pub releases: Vec<PublishedRelease>,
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
    match &request.source {
        AddonSource::Modrinth(addon) => modrinth::project_page(ctx, request, &addon.id).await,
        AddonSource::CurseForge(addon) => {
            curseforge::project_page(ctx, request, &addon.project).await
        }
        AddonSource::Hangar(addon) => hangar::page(ctx, request, &addon.project).await,
        AddonSource::Spigot(addon) => spigot::project_page(ctx, &addon.resource).await,
        AddonSource::GitHub(addon) => github::project_page(ctx, &addon.repository).await,
        addon => Err(miette!("there is no page for {}", kind_label(addon.kind()))),
    }
}

pub const KINDS_WITH_A_PROJECT_PAGE: [AddonKind; 5] = [
    AddonKind::Modrinth,
    AddonKind::CurseForge,
    AddonKind::Hangar,
    AddonKind::Spigot,
    AddonKind::GitHub,
];
