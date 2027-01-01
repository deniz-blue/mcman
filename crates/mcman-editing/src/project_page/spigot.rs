use base64::{engine::general_purpose::STANDARD, Engine};
use jiff::Timestamp;
use mcman_api::spiget::{SpigetClient, SpigetResource, SpigetVersion};
use mcman_edit::ReleaseFile;
use miette::{IntoDiagnostic, Result};

use crate::{
    project_page::{PageLink, ProjectPage},
    providers::{ListedChannel, PublishedProject, PublishedRelease},
};
use mcman_resolve::{
    addon::spigot::{file_name, find_resource},
    context::AppContext,
};

const SITE: &str = "https://www.spigotmc.org/";
const RELEASES_SHOWN: u32 = 25;

pub(crate) fn date_of(seconds: i64) -> Option<String> {
    let moment = Timestamp::from_second(seconds)
        .ok()
        .filter(|_| seconds > 0)?;

    Some(moment.strftime("%Y-%m-%d").to_string())
}

pub(super) async fn project_page(ctx: &AppContext, project: &str) -> Result<ProjectPage> {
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
        .map(|version| release(&client, &resource, version))
        .collect();

    Ok(ProjectPage {
        releases,
        body: body_of(&resource),
        project: PublishedProject {
            authors,
            icon: Some(client.icon_url(resource.id)),
            ..resource.into()
        },
    })
}

fn body_of(resource: &SpigetResource) -> String {
    resource
        .description
        .as_ref()
        .and_then(|written| STANDARD.decode(written).ok())
        .map(|html| String::from_utf8_lossy(&html).into_owned())
        .unwrap_or_default()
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

fn release(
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

    PublishedRelease {
        file: ReleaseFile {
            version_id: version.id.to_string(),
            file_name: file_name(resource, &version),
            version_number: version.name,
            url,
            ..ReleaseFile::default()
        },
        date: date_of(version.release_date),
        channel: Some(ListedChannel::Release),
        ..PublishedRelease::default()
    }
}
