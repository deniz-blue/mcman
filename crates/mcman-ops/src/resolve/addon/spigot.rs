use std::error::Error;

use mcman_api::spiget::{SpigetClient, SpigetResource, SpigetVersion};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{download::DownloadAddon, spigot::SpigotAddon},
    package::{source::download::Download, ResolvedPackage},
    project_kind::ProjectKind,
};
use mcman_output::TaskHandle;
use miette::Report;
use url::Url;

use crate::{
    context::AppContext,
    package_cache::download::{find_stored_object, is_a_zip, StoreDownloadError},
    resolve::{
        addon::{exact, mod_or_plugin_folder, no_build},
        FetchedThisRun, ProviderError, Resolved,
    },
};

pub async fn resolve(
    ctx: &AppContext,
    addon: &SpigotAddon,
    folder: &RelativePath,
    this_run: &FetchedThisRun,
    parent: &TaskHandle,
) -> Result<Resolved<SpigotAddon>, ProviderError> {
    if mod_or_plugin_folder(folder) == Some(ProjectKind::Mod) {
        let way_out = "SpigotMC only has plugins, so move it to `plugins/`.";

        return Err(no_build(folder, ProjectKind::Mod, &addon.resource, way_out));
    }

    let client = client(ctx);
    let resource = find_resource(&client, &addon.resource).await?;
    refuse_what_cannot_be_downloaded(&resource)?;
    let version =
        match exact(&addon.version) {
            Some(wanted) => numbered_version(&client, &resource, wanted).await?,
            None => newest_version(&client, resource.id).await?.ok_or_else(|| {
                ProviderError::NotFound {
                    kind: "version of",
                    name: resource.name.clone(),
                }
            })?,
        };
    let is_newest = version.id == resource.version.id;
    let request = DownloadAddon {
        url: client.download_url(resource.id, version.id, is_newest),
        path: RelativePath::parse(&file_name(&resource, &version))?,
        checksums: None,
        size: None,
    };
    let download = match this_run.pin_download(ctx, &request, parent).await {
        Ok(download) => download,
        Err(error) => {
            return Err(unavailable(&client, resource.id, version.id, error.into()).await);
        }
    };
    let stored = find_stored_object(&ctx.store, &download).await?;
    let is_a_jar = match stored {
        Some(object) => is_a_zip(ctx, &object.key)?,
        None => false,
    };
    if !is_a_jar {
        let cause = "SpigotMC did not send a jar".into();

        return Err(unavailable(&client, resource.id, version.id, cause).await);
    }
    let resolved = SpigotAddon {
        resource: addon.resource.clone(),
        version: Some(version.id.to_string()),
    };

    Ok(Resolved {
        version_number: Some(version.name),
        ..Resolved::new(resolved, ResolvedPackage::from(download))
    })
}

pub fn client(ctx: &AppContext) -> SpigetClient {
    SpigetClient::with_base_url(ctx.cached_http.clone(), &ctx.api_urls.spiget)
}

pub fn resource_id(written: &str) -> Option<u64> {
    written.rsplit('.').next()?.parse().ok()
}

pub async fn find_resource(
    client: &SpigetClient,
    written: &str,
) -> Result<SpigetResource, ProviderError> {
    let found = match resource_id(written) {
        Some(id) => client.resource(id).await?,
        None => None,
    };

    found.ok_or_else(|| ProviderError::NotFound {
        kind: "SpigotMC resource",
        name: written.to_owned(),
    })
}

pub(crate) async fn explain(
    ctx: &AppContext,
    download: &Download,
    error: StoreDownloadError,
) -> Report {
    let client = client(ctx);

    match client.version_behind(&download.url) {
        Some((resource, version)) => {
            Report::new(unavailable(&client, resource, version, error.into()).await)
        }
        None => Report::new(error),
    }
}

async fn unavailable(
    client: &SpigetClient,
    resource: u64,
    version: u64,
    cause: Box<dyn Error + Send + Sync>,
) -> ProviderError {
    let (found, locked, newest) = futures::join!(
        client.resource(resource),
        client.version(resource, version),
        client.newest_version(resource),
    );
    let name = found.ok().flatten().map(|resource| resource.name);
    let locked = locked.ok().flatten().map(|version| version.name);
    let newest = newest.ok().flatten().map(|version| version.name);

    let name = name.unwrap_or_else(|| format!("resource {resource}"));
    let locked = locked.unwrap_or_else(|| version.to_string());

    ProviderError::SpigotVersionUnavailable {
        locked: format!("`{name}` {locked}"),
        newest: newest.unwrap_or_else(|| "unknown".to_owned()),
        cause,
    }
}

fn refuse_what_cannot_be_downloaded(resource: &SpigetResource) -> Result<(), ProviderError> {
    let name = resource.name.clone();
    if resource.premium {
        return Err(ProviderError::SpigotPaid { name });
    }
    if !resource.external {
        return Ok(());
    }
    let url = resource.file.external_url.clone().unwrap_or_default();
    let way_out = match github_repository_with_releases(&url) {
        Some(repository) => format!("Add it with `use github {repository}`."),
        None => "Add the file itself with `use download`.".to_owned(),
    };

    Err(ProviderError::SpigotExternal { name, url, way_out })
}

fn github_repository_with_releases(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let mut segments = url.path_segments()?;
    let (owner, repository) = (segments.next()?, segments.next()?);
    let is_releases = url.host_str() == Some("github.com") && segments.next() == Some("releases");

    is_releases.then(|| format!("{owner}/{repository}"))
}

async fn numbered_version(
    client: &SpigetClient,
    resource: &SpigetResource,
    wanted: &str,
) -> Result<SpigetVersion, ProviderError> {
    let found = match wanted.parse() {
        Ok(version) => client.version(resource.id, version).await?,
        Err(_) => None,
    };

    found.ok_or_else(|| ProviderError::NotFound {
        kind: "SpigotMC version id",
        name: format!("{} {wanted}", resource.name),
    })
}

async fn newest_version(
    client: &SpigetClient,
    resource: u64,
) -> Result<Option<SpigetVersion>, ProviderError> {
    Ok(client.newest_version(resource).await?)
}

fn slug(resource: &SpigetResource) -> Option<&str> {
    let after_folder = resource.file.url.strip_prefix("resources/")?;
    let (slug, _) = after_folder.split_once('/')?;

    slug.rsplit_once('.').map(|(slug, _)| slug)
}

pub fn file_name(resource: &SpigetResource, version: &SpigetVersion) -> String {
    let slug = slug(resource).map_or_else(|| resource.id.to_string(), str::to_owned);

    sanitize_filename::sanitize(format!("{slug}-{}.jar", version.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resource_is_named_by_its_id_with_or_without_its_slug() {
        assert_eq!(resource_id("6245"), Some(6245));
        assert_eq!(resource_id("placeholderapi.6245"), Some(6245));
        assert_eq!(resource_id("placeholderapi"), None);
    }

    #[test]
    fn only_a_github_releases_link_names_a_repository() {
        let found =
            github_repository_with_releases("https://github.com/Shynixn/BlockBall/releases/latest");

        assert_eq!(found.as_deref(), Some("Shynixn/BlockBall"));
        assert_eq!(
            github_repository_with_releases("https://essentialsx.net/downloads"),
            None
        );
    }
}
