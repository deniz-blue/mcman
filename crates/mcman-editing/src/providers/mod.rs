pub(crate) mod curseforge;
pub(crate) mod github;
pub(crate) mod hangar;
pub mod modrinth;
pub(crate) mod spigot;

use mcman_edit::ProjectVersion;
use mcman_model::lockfile::File;
use url::Url;

use crate::{
    describe::Support,
    project_page::{Licence, PageLink, Picture, ProjectDependency},
};

pub(crate) fn day_of(timestamp: &str) -> Option<String> {
    Some(timestamp.chars().take(10).collect()).filter(|day: &String| !day.is_empty())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedProject {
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
    pub page: Option<Url>,
    pub links: Vec<PageLink>,
    pub relative_links_from: Option<String>,
    pub relative_pictures_from: Option<String>,
    pub gallery: Vec<Picture>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedRelease {
    pub version: ProjectVersion,
    pub other_files: Vec<File>,
    pub date: Option<String>,
    pub channel: Option<ListedChannel>,
    pub page: Option<Url>,
    pub changelog: String,
    pub dependencies: Vec<ProjectDependency>,
    pub minecraft: Vec<String>,
    pub loaders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "kebab-case")]
pub enum ListedChannel {
    Release,
    Beta,
    Alpha,
    Snapshot,
    PreRelease,
    #[strum(transparent)]
    Named(String),
}
