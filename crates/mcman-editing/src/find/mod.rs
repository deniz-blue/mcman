use mcman_model::addons::github::RepositoryName;
use std::path::PathBuf;

use mcman_edit::{PackHeader, ReleaseFile};
use miette::Result;

use crate::{candidate::Candidate, link::Link, source_kind::SourceKind};
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::context::AppContext;

pub(super) mod curseforge;
pub(super) mod github;
pub(super) mod hangar;
pub mod local;
mod maven;
mod modrinth;
mod server;
mod spigot;

const RESULTS: u32 = 20;

#[derive(Clone, Debug)]
pub struct FindRequest {
    pub header: PackHeader,
    pub kind: Option<ProjectKind>,
    pub source: SourceKind,
    pub text: String,
    pub root: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub title: String,
    pub note: String,
    pub downloads: Option<u64>,
    pub description: String,
    pub icon: Option<String>,
    pub next_step: NextStep,
    pub can_be_added: bool,
}

impl SearchResult {
    pub fn new(title: impl Into<String>, next_step: NextStep) -> Self {
        Self {
            title: title.into(),
            note: String::new(),
            downloads: None,
            description: String::new(),
            icon: None,
            next_step,
            can_be_added: true,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn with_icon(mut self, icon: Option<String>) -> Self {
        self.icon = icon;
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextStep {
    Add(Candidate),
    Open(GitHubListing),
    Type(String),
    Download(ReleaseFile),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitHubListing {
    Releases {
        repository: RepositoryName,
    },
    Assets {
        repository: RepositoryName,
        tag: String,
        is_latest: bool,
        assets: Vec<String>,
    },
}

pub async fn search(ctx: &AppContext, request: &FindRequest) -> Result<Vec<SearchResult>> {
    let link =
        Link::read(&request.text).filter(|link| link.source(&request.root) == request.source);

    match request.source {
        SourceKind::Modrinth => modrinth::find(ctx, request, link).await,
        SourceKind::CurseForge => curseforge::find(ctx, request, link).await,
        SourceKind::Hangar => hangar::find(ctx, request, link).await,
        SourceKind::Spigot => spigot::find(ctx, request, link).await,
        SourceKind::GitHub => github::find(ctx, request, link).await,
        SourceKind::Maven => maven::find(ctx, request, link).await,
        SourceKind::Url => Ok(local::url(request)),
        SourceKind::File | SourceKind::Folder => local::browse(request),
        SourceKind::PaperMc | SourceKind::Fabric | SourceKind::NeoForge | SourceKind::Forge => {
            Ok(server::find(request))
        }
    }
}

pub async fn open(ctx: &AppContext, listing: &GitHubListing) -> Result<Vec<SearchResult>> {
    match listing {
        GitHubListing::Releases { repository } => github::releases(ctx, repository).await,
        GitHubListing::Assets {
            repository,
            tag,
            is_latest,
            assets,
        } => Ok(github::assets(repository, tag, *is_latest, assets)),
    }
}
