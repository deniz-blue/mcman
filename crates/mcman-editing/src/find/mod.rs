use mcman_model::addons::{github::GitHubAddon, AddonKind, AddonSource};
use std::path::PathBuf;

use mcman_edit::{PackHeader, ReleaseFile};
use miette::Result;

use crate::providers::{hangar, PublishedProject};
use mcman_model::project_kind::ProjectKind;
use mcman_resolve::context::AppContext;

pub(super) mod curseforge;
pub(super) mod github;
pub mod local;
mod maven;
mod modrinth;
mod server;
mod spigot;

pub(crate) const RESULTS: u32 = 20;

#[derive(Clone, Debug)]
pub struct FindRequest {
    pub header: PackHeader,
    pub kind: Option<ProjectKind>,
    pub source: AddonKind,
    pub text: String,
    pub root: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub project: PublishedProject,
    pub note: String,
    pub next_step: NextStep,
    pub can_be_added: bool,
}

impl SearchResult {
    pub fn new(title: impl Into<String>, next_step: NextStep) -> Self {
        let project = PublishedProject {
            title: title.into(),
            ..PublishedProject::default()
        };

        Self::of(project, next_step)
    }

    pub fn of(project: PublishedProject, next_step: NextStep) -> Self {
        Self {
            project,
            note: String::new(),
            next_step,
            can_be_added: true,
        }
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.project.summary = description.into();
        self
    }

    pub fn with_icon(mut self, icon: Option<String>) -> Self {
        self.project.icon = icon;
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextStep {
    Add(AddonSource),
    Open(GitHubListing),
    Type(String),
    Download(ReleaseFile),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitHubListing {
    Releases(GitHubAddon),
    Assets {
        release: GitHubAddon,
        is_latest: bool,
        assets: Vec<String>,
    },
}

pub async fn search(ctx: &AppContext, request: &FindRequest) -> Result<Vec<SearchResult>> {
    let written = request.text.parse().ok();

    match request.source {
        AddonKind::Modrinth => modrinth::find(ctx, request, written).await,
        AddonKind::CurseForge => curseforge::find(ctx, request, written).await,
        AddonKind::Hangar => hangar::search(ctx, request, written).await,
        AddonKind::Spigot => spigot::find(ctx, request, written).await,
        AddonKind::GitHub => github::find(ctx, request, written).await,
        AddonKind::Maven => maven::find(ctx, request, written).await,
        AddonKind::Download => Ok(local::url(request)),
        AddonKind::File | AddonKind::Folder => local::browse(request),
        AddonKind::PaperMc | AddonKind::Fabric | AddonKind::NeoForge | AddonKind::Forge => {
            Ok(server::find(request))
        }
        AddonKind::Jenkins | AddonKind::BuildTools | AddonKind::Git => Ok(Vec::new()),
    }
}

pub async fn open(ctx: &AppContext, listing: &GitHubListing) -> Result<Vec<SearchResult>> {
    match listing {
        GitHubListing::Releases(addon) => github::releases(ctx, &addon.repository).await,
        GitHubListing::Assets {
            release,
            is_latest,
            assets,
        } => Ok(github::assets(release, *is_latest, assets)),
    }
}
