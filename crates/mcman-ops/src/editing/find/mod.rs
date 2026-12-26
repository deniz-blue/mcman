use std::path::PathBuf;

use mcman_edit::{PackHeader, Release};
use miette::Result;

use crate::{
    context::AppContext,
    editing::{Candidate, Link, ProjectKind, SourceKind},
};

pub(super) mod curseforge;
pub(super) mod github;
pub(super) mod hangar;
mod local;
mod maven;
mod modrinth;
mod server;
mod spigot;

pub use local::typed_path;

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
pub struct Found {
    pub title: String,
    pub note: String,
    pub downloads: Option<u64>,
    pub description: String,
    pub icon: Option<String>,
    pub then: Then,
    pub can_be_added: bool,
}

impl Found {
    pub fn new(title: impl Into<String>, then: Then) -> Self {
        Self {
            title: title.into(),
            note: String::new(),
            downloads: None,
            description: String::new(),
            icon: None,
            then,
            can_be_added: true,
        }
    }

    pub fn described(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn pictured(mut self, icon: Option<String>) -> Self {
        self.icon = icon;
        self
    }

    pub fn noted(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Add(Candidate),
    Open(Drill),
    Type(String),
    Download(Release),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drill {
    Releases {
        repository: String,
    },
    Assets {
        repository: String,
        tag: String,
        is_latest: bool,
        assets: Vec<String>,
    },
}

pub async fn find(ctx: &AppContext, request: &FindRequest) -> Result<Vec<Found>> {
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

pub async fn open(ctx: &AppContext, drill: &Drill) -> Result<Vec<Found>> {
    match drill {
        Drill::Releases { repository } => github::releases(ctx, repository).await,
        Drill::Assets {
            repository,
            tag,
            is_latest,
            assets,
        } => Ok(github::assets(repository, tag, *is_latest, assets)),
    }
}
