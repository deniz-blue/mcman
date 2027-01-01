use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};
use jiff::Timestamp;
use mcman_api::spiget::{SpigetClient, SpigetResource, SpigetVersion};
use mcman_edit::ReleaseFile;
use mcman_model::{
    addons::{
        spigot::{resource_id, SpigotAddon},
        AddonSource,
    },
    version::exact_version,
};
use mcman_resolve::{
    addon::spigot::{file_name, find_resource},
    context::AppContext,
};
use miette::{IntoDiagnostic, Result};

use crate::{
    describe::DescribeAddon,
    find::{FindRequest, NextStep, SearchResult, RESULTS},
    project_page::{PageLink, ProjectPage},
    providers::{ListedChannel, PublishedProject, PublishedRelease},
};

const SITE: &str = "https://www.spigotmc.org/";
const RELEASES_SHOWN: u32 = 25;

fn project_of(client: &SpigetClient, resource: SpigetResource) -> PublishedProject {
    PublishedProject {
        icon: Some(client.icon_url(resource.id)),
        ..resource.into()
    }
}

fn found_resource(
    client: &SpigetClient,
    resource: SpigetResource,
    version: Option<String>,
) -> SearchResult {
    let addon = AddonSource::Spigot(SpigotAddon {
        resource: resource.id.to_string(),
        version: version.clone(),
    });
    let refusal = match (resource.premium, resource.external) {
        (true, _) => Some("paid"),
        (false, true) => Some("not hosted on SpigotMC"),
        (false, false) => None,
    };
    let can_be_added = refusal.is_none();
    let note = refusal.map_or_else(|| version.unwrap_or_default(), str::to_owned);

    SearchResult {
        can_be_added,
        ..SearchResult::of(project_of(client, resource), NextStep::Add(addon)).with_note(note)
    }
}

pub(crate) async fn search(
    ctx: &AppContext,
    request: &FindRequest,
    written: Option<AddonSource>,
) -> Result<Vec<SearchResult>> {
    let client = ctx.spiget();

    if let Some(AddonSource::Spigot(SpigotAddon { resource, version })) = written {
        let named = find_resource(&client, &resource).await.into_diagnostic()?;

        return Ok(vec![found_resource(&client, named, version)]);
    }

    let resources = client
        .search(request.text.trim(), RESULTS)
        .await
        .into_diagnostic()?;

    Ok(resources
        .into_iter()
        .filter(|resource| !resource.premium)
        .map(|resource| found_resource(&client, resource, None))
        .collect())
}

impl From<SpigetResource> for PublishedProject {
    fn from(resource: SpigetResource) -> Self {
        let page = Some(format!("{SITE}resources/{}/", resource.id));
        let fixed = [
            ("page", page),
            ("source", resource.source_code_link),
            ("download", resource.file.external_url),
            ("donate", resource.donation_link),
        ];
        let links = fixed
            .into_iter()
            .filter_map(|(label, url)| {
                Some(PageLink {
                    label: label.to_owned(),
                    url: url.filter(|url| !url.is_empty())?,
                })
            })
            .collect();

        PublishedProject {
            links,
            id: resource.id.to_string(),
            slug: resource.id.to_string(),
            title: resource.name,
            summary: resource.tag,
            downloads: Some(resource.downloads),
            follows: Some(resource.likes),
            relative_links_from: Some(SITE.to_owned()),
            relative_pictures_from: Some(SITE.to_owned()),
            ..PublishedProject::default()
        }
    }
}

fn body_of(resource: &SpigetResource) -> String {
    resource
        .description
        .as_ref()
        .and_then(|written| STANDARD.decode(written).ok())
        .map(|html| String::from_utf8_lossy(&html).into_owned())
        .unwrap_or_default()
}

pub(crate) async fn page(ctx: &AppContext, project: &str) -> Result<ProjectPage> {
    let client = ctx.spiget();
    let resource = find_resource(&client, project).await.into_diagnostic()?;
    let author = async {
        match resource.author {
            Some(author) => client.author(author.id).await,
            None => Ok(None),
        }
    };
    let (author, versions) =
        futures::join!(author, client.newest_versions(resource.id, RELEASES_SHOWN));
    let versions = versions.into_diagnostic()?.unwrap_or_default();

    let authors = author
        .into_diagnostic()?
        .map(|author| author.name)
        .into_iter()
        .collect();
    let releases = versions
        .into_iter()
        .map(|version| download_of(&client, &resource, version))
        .collect();

    Ok(ProjectPage {
        releases,
        body: body_of(&resource),
        project: PublishedProject {
            authors,
            ..project_of(&client, resource)
        },
    })
}

fn date_of(seconds: i64) -> Option<String> {
    let moment = Timestamp::from_second(seconds)
        .ok()
        .filter(|_| seconds > 0)?;

    Some(moment.strftime("%Y-%m-%d").to_string())
}

impl From<SpigetVersion> for PublishedRelease {
    fn from(version: SpigetVersion) -> Self {
        Self {
            file: ReleaseFile {
                version_id: version.id.to_string(),
                version_number: version.name,
                ..ReleaseFile::default()
            },
            date: date_of(version.release_date),
            channel: Some(ListedChannel::Release),
            ..Self::default()
        }
    }
}

fn download_of(
    client: &SpigetClient,
    resource: &SpigetResource,
    version: SpigetVersion,
) -> PublishedRelease {
    let is_newest = version.id == resource.version.id;
    let can_be_downloaded = !resource.external && !resource.premium;
    let url = if can_be_downloaded {
        client.download_url(resource.id, version.id, is_newest)
    } else {
        String::new()
    };
    let file_name = file_name(resource, &version);
    let release = PublishedRelease::from(version);

    PublishedRelease {
        file: ReleaseFile {
            file_name,
            url,
            ..release.file
        },
        ..release
    }
}

#[async_trait]
impl DescribeAddon for SpigotAddon {
    async fn info(&self, ctx: &AppContext) -> Result<PublishedProject> {
        let client = ctx.spiget();
        let resource = find_resource(&client, &self.resource)
            .await
            .into_diagnostic()?;

        Ok(PublishedProject {
            page: self.page(),
            ..project_of(&client, resource)
        })
    }

    async fn version_info(&self, ctx: &AppContext) -> Result<Option<PublishedRelease>> {
        let pinned =
            exact_version(self.version.as_deref()).and_then(|version| version.parse().ok());
        let (Some(resource), Some(version)) = (resource_id(&self.resource), pinned) else {
            return Ok(None);
        };
        let found = ctx
            .spiget()
            .version(resource, version)
            .await
            .into_diagnostic()?;

        Ok(found.map(PublishedRelease::from))
    }
}
