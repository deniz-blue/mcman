pub(crate) mod hangar;

use url::Url;

use crate::{
    describe::Support,
    project_page::{Licence, PageLink, Picture},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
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
