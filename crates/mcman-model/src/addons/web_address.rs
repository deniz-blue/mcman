use std::str::FromStr;

use mcman_kdl::KdlVariant;
use miette::Diagnostic;
use thiserror::Error;
use url::Url;

use crate::addons::{
    curseforge::CurseForgeAddon, download::DownloadAddon, github::GitHubAddon, hangar::HangarAddon,
    maven::MavenAddon, modrinth::ModrinthAddon, spigot::SpigotAddon, AddonSource,
};

const MODRINTH_FILE_HOST: &str = "cdn.modrinth.com";
const HANGAR_FILE_HOST: &str = "hangarcdn.papermc.io";

#[derive(Debug, Error, Diagnostic, PartialEq, Eq)]
#[error("`{text}` is not the address of an addon")]
#[diagnostic(code(mcman::not_an_addon_address))]
pub struct NotAnAddonAddress {
    pub text: String,
}

impl FromStr for AddonSource {
    type Err = NotAnAddonAddress;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();

        named_by_site_and_project(text)
            .or_else(|| found_at(text))
            .ok_or_else(|| NotAnAddonAddress {
                text: text.to_owned(),
            })
    }
}

fn named_by_site_and_project(text: &str) -> Option<AddonSource> {
    let (site, project) = text.split_once('/')?;
    let is = |type_name: &str| site.eq_ignore_ascii_case(type_name);
    if is(GitHubAddon::TYPE_NAME) {
        return Some(AddonSource::GitHub(GitHubAddon {
            repository: project.parse().ok()?,
            tag: None,
            asset: None,
        }));
    }
    if project.is_empty() || project.contains('/') || project.contains(char::is_whitespace) {
        return None;
    }
    let project = project.to_owned();

    if is(ModrinthAddon::TYPE_NAME) {
        Some(AddonSource::Modrinth(ModrinthAddon::new(project, None)))
    } else if is(CurseForgeAddon::TYPE_NAME) {
        Some(AddonSource::CurseForge(CurseForgeAddon {
            project,
            version: None,
            channel: None,
        }))
    } else if is(HangarAddon::TYPE_NAME) {
        Some(AddonSource::Hangar(HangarAddon {
            project,
            version: None,
        }))
    } else if is(SpigotAddon::TYPE_NAME) {
        Some(AddonSource::Spigot(SpigotAddon {
            resource: project,
            version: None,
        }))
    } else {
        None
    }
}

impl AddonSource {
    pub fn is_on_a_file_host(text: &str) -> bool {
        web_address(text.trim()).is_some_and(|address| {
            matches!(
                address.host_str(),
                Some(MODRINTH_FILE_HOST | HANGAR_FILE_HOST)
            )
        })
    }
}

fn web_address(text: &str) -> Option<Url> {
    if text.contains(char::is_whitespace) {
        return None;
    }
    let has_scheme = text.starts_with("https://") || text.starts_with("http://");
    let address = if has_scheme {
        Url::parse(text)
    } else {
        Url::parse(&format!("https://{text}"))
    };

    address.ok()
}

fn found_at(text: &str) -> Option<AddonSource> {
    let page = web_address(text)?;
    let host = page.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let path: Vec<&str> = page
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .collect();

    let on_its_site = match host {
        "modrinth.com" => ModrinthAddon::on_page(&path).map(AddonSource::Modrinth),
        MODRINTH_FILE_HOST => ModrinthAddon::on_cdn(&path).map(AddonSource::Modrinth),
        HANGAR_FILE_HOST => HangarAddon::on_cdn(&path).map(AddonSource::Hangar),
        "curseforge.com" => CurseForgeAddon::on_page(&path).map(AddonSource::CurseForge),
        "hangar.papermc.io" => HangarAddon::on_page(&path).map(AddonSource::Hangar),
        "spigotmc.org" => SpigotAddon::on_page(&path, &page).map(AddonSource::Spigot),
        "github.com" => GitHubAddon::on_page(&path).map(AddonSource::GitHub),
        _ => MavenAddon::on_page(host, &path).map(AddonSource::Maven),
    };

    on_its_site.or_else(|| DownloadAddon::at(text).map(AddonSource::Download))
}
