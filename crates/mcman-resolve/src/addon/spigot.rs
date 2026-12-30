use std::error::Error;

use async_trait::async_trait;
use mcman_api::spiget::{SpigetClient, SpigetResource, SpigetVersion};
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::github::RepositoryName;
use mcman_model::{
    addons::{download::DownloadAddon, spigot::SpigotAddon, AddonSource},
    package::{source::download::Download, ResolvedPackage},
};
use miette::Report;
use url::Url;

use crate::{
    addon::{exact, ResolveAddon, ResolveContext, ResolvedAddon},
    context::AppContext,
    error::ProviderError,
    package_cache::download::{find_stored_object, is_a_zip, StoreDownloadError},
    Resolved,
};

#[async_trait]
impl ResolveAddon for SpigotAddon {
    async fn resolve(&self, context: &ResolveContext<'_>) -> Result<ResolvedAddon, ProviderError> {
        let way_out = "SpigotMC only has plugins, so move it to `plugins/`.";
        context.refuse_mods_folder(&self.resource, way_out)?;
        let lookup = SpigotLookup::new(context, self).await?;

        let version = lookup.version().await?;
        let download = lookup.jar_of(&version).await?;
        let resolved = AddonSource::Spigot(Self {
            resource: self.resource.clone(),
            version: Some(version.id.to_string()),
        });

        Ok(Resolved {
            version_number: Some(version.name),
            ..Resolved::new(resolved, ResolvedPackage::from(download))
        })
    }
}

struct SpigotLookup<'a> {
    context: &'a ResolveContext<'a>,
    addon: &'a SpigotAddon,
    client: SpigetClient,
    resource: SpigetResource,
}

impl<'a> SpigotLookup<'a> {
    async fn new(
        context: &'a ResolveContext<'a>,
        addon: &'a SpigotAddon,
    ) -> Result<Self, ProviderError> {
        let client = context.app.spiget();
        let resource = find_resource(&client, &addon.resource).await?;
        refuse_what_cannot_be_downloaded(&resource)?;

        Ok(Self {
            context,
            addon,
            client,
            resource,
        })
    }

    async fn version(&self) -> Result<SpigetVersion, ProviderError> {
        if let Some(wanted) = exact(&self.addon.version) {
            return self.numbered_version(wanted).await;
        }
        let newest = self.client.newest_version(self.resource.id).await?;

        newest.ok_or_else(|| ProviderError::NotFound {
            kind: "version of",
            name: self.resource.name.clone(),
        })
    }

    async fn numbered_version(&self, wanted: &str) -> Result<SpigetVersion, ProviderError> {
        let found = match wanted.parse() {
            Ok(version) => self.client.version(self.resource.id, version).await?,
            Err(_) => None,
        };

        found.ok_or_else(|| ProviderError::NotFound {
            kind: "SpigotMC version id",
            name: format!("{} {wanted}", self.resource.name),
        })
    }

    async fn jar_of(&self, version: &SpigetVersion) -> Result<Download, ProviderError> {
        let resource = self.resource.id;
        let is_newest = version.id == self.resource.version.id;
        let request = DownloadAddon {
            url: self.client.download_url(resource, version.id, is_newest),
            path: RelativePath::parse(&file_name(&self.resource, version))?,
            checksums: None,
            size: None,
        };
        let download = match self.context.pin_download(&request).await {
            Ok(download) => download,
            Err(error) => {
                return Err(unavailable(&self.client, resource, version.id, error.into()).await);
            }
        };
        if !self.is_a_jar(&download).await? {
            let cause = "SpigotMC did not send a jar".into();

            return Err(unavailable(&self.client, resource, version.id, cause).await);
        }

        Ok(download)
    }

    async fn is_a_jar(&self, download: &Download) -> Result<bool, ProviderError> {
        let app = self.context.app;

        Ok(match find_stored_object(&app.store, download).await? {
            Some(object) => is_a_zip(app, &object.key)?,
            None => false,
        })
    }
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
    let client = ctx.spiget();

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
    let (found, locked, latest) = futures::join!(
        client.resource(resource),
        client.version(resource, version),
        client.newest_version(resource),
    );
    let name = found.ok().flatten().map(|resource| resource.name);
    let locked = locked.ok().flatten().map(|version| version.name);
    let latest = latest.ok().flatten().map(|version| version.name);

    let name = name.unwrap_or_else(|| format!("resource {resource}"));
    let locked = locked.unwrap_or_else(|| version.to_string());

    ProviderError::SpigotVersionUnavailable {
        locked: format!("`{name}` {locked}"),
        latest: latest.unwrap_or_else(|| "unknown".to_owned()),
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

fn github_repository_with_releases(url: &str) -> Option<RepositoryName> {
    let url = Url::parse(url).ok()?;
    let mut segments = url.path_segments()?;
    let (owner, repository) = (segments.next()?, segments.next()?);
    let is_releases = url.host_str() == Some("github.com") && segments.next() == Some("releases");

    if !is_releases {
        return None;
    }

    format!("{owner}/{repository}").parse().ok()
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

        assert_eq!(
            found.map(|name| name.to_string()).as_deref(),
            Some("Shynixn/BlockBall")
        );
        assert_eq!(
            github_repository_with_releases("https://github.com//x/releases"),
            None
        );
        assert_eq!(
            github_repository_with_releases("https://essentialsx.net/downloads"),
            None
        );
    }
}
