mod curseforge;
mod github;
mod hangar;
mod modrinth;

use mcman_edit::Release;
use miette::{miette, Result};

use crate::{
    context::AppContext,
    editing::{DatedRelease, SourceKind},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    pub source: SourceKind,
    pub project: String,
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
pub struct ProjectSummary {
    pub title: String,
    pub summary: String,
    pub icon: Option<String>,
    pub client: Option<Support>,
    pub server: Option<Support>,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Required,
    Optional,
    Unsupported,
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
    pub dependencies: Vec<Dependency>,
    pub minecraft: Vec<String>,
    pub loaders: Vec<String>,
    pub other_files: Vec<Release>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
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

pub async fn project_page(ctx: &AppContext, request: &PageRequest) -> Result<ProjectPage> {
    match request.source {
        SourceKind::Modrinth => modrinth::project_page(ctx, request).await,
        SourceKind::CurseForge => curseforge::project_page(ctx, request).await,
        SourceKind::Hangar => hangar::project_page(ctx, request).await,
        SourceKind::GitHub => github::project_page(ctx, request).await,
        source => Err(miette!("there is no page for {}", source.name())),
    }
}

pub async fn project_summary(
    ctx: &AppContext,
    source: SourceKind,
    project: &str,
) -> Result<ProjectSummary> {
    match source {
        SourceKind::Modrinth => modrinth::project_summary(ctx, project).await,
        SourceKind::CurseForge => curseforge::project_summary(ctx, project).await,
        SourceKind::Hangar => hangar::project_summary(ctx, project).await,
        SourceKind::GitHub => github::project_summary(ctx, project).await,
        source => Err(miette!("there is no page for {}", source.name())),
    }
}

pub fn has_project_page(source: SourceKind) -> bool {
    matches!(
        source,
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar | SourceKind::GitHub
    )
}
