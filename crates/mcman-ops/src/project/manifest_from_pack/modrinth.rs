use std::collections::HashMap;

use mcman_api::modrinth::{
    ModrinthClient, ModrinthHashAlgorithm, ModrinthProject, ModrinthProjectId, ModrinthVersion,
    ModrinthVersionId,
};
use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_model::{
    addons::{download::DownloadAddon, modrinth::ModrinthAddon, AddonSource},
    package::source::download::Download,
    platform::Platform,
};
use miette::Result;

use super::PackDownload;

use mcman_resolve::{
    context::AppContext, modrinth_projects::fetch_projects, modrinth_versions::fetch_versions,
};

pub(super) struct ModrinthFiles {
    versions_by_url: HashMap<String, ModrinthVersion>,
    projects: HashMap<ModrinthProjectId, ModrinthProject>,
    platform_loaders: Vec<String>,
}

impl ModrinthFiles {
    pub async fn fetch(
        ctx: &AppContext,
        downloads: &[&PackDownload<'_>],
        platforms: &[Platform],
    ) -> Result<Self> {
        let client = ctx.modrinth();
        let mut named = Vec::new();
        let mut unnamed = Vec::new();
        for listed in downloads {
            if let Some(AddonSource::Modrinth(addon)) = &listed.package.source {
                let version = addon.version.clone().map(ModrinthVersionId);
                let url = listed.download.url.as_str();
                named.extend(version.map(|version| (url, version)));
            } else {
                unnamed.push(listed.download);
            }
        }
        let mut versions_by_url = recorded_versions(&client, &named).await?;
        versions_by_url.extend(versions_of_contents(&client, &unnamed).await?);

        let mut project_ids: Vec<ModrinthProjectId> = versions_by_url
            .values()
            .map(|version| version.project_id.clone())
            .collect();
        project_ids.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        project_ids.dedup();

        let projects = fetch_projects(&client, &project_ids)
            .await?
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect();

        Ok(Self {
            versions_by_url,
            projects,
            platform_loaders: Platform::loaders(platforms),
        })
    }

    pub fn title_of(&self, download: &Download) -> Option<&str> {
        let version = self.versions_by_url.get(&download.url)?;

        Some(&self.projects.get(&version.project_id)?.title)
    }

    pub fn source_of(&self, download: &Download) -> AddonSource {
        let file_name = download.path.without_parent();

        match self.addon_of(download, &file_name) {
            Some(addon) => AddonSource::Modrinth(addon),
            None => AddonSource::Download(DownloadAddon {
                url: download.url.clone(),
                path: file_name,
                checksums: Some(download.checksums.clone()),
                size: download.size,
            }),
        }
    }

    fn addon_of(&self, download: &Download, file_name: &RelativePath) -> Option<ModrinthAddon> {
        let version = self.versions_by_url.get(&download.url)?;
        let slug = &self.projects.get(&version.project_id)?.slug;
        let file_name = file_name.to_string();
        let is_primary_file = version.primary_file()?.filename == file_name;
        let can_be_named = version.files.iter().any(|file| file.filename == file_name)
            && !file_name.contains(char::is_whitespace);
        let first_loader = version.loaders.first()?;
        let runs_on_platform = version
            .loaders
            .iter()
            .any(|loader| self.platform_loaders.contains(loader));

        (is_primary_file || can_be_named).then(|| ModrinthAddon {
            loader: (!runs_on_platform).then(|| first_loader.clone()),
            files: if is_primary_file {
                Vec::new()
            } else {
                vec![file_name]
            },
            ..ModrinthAddon::new(slug, Some(version.id.to_string()))
        })
    }
}

async fn recorded_versions(
    client: &ModrinthClient,
    recorded: &[(&str, ModrinthVersionId)],
) -> Result<HashMap<String, ModrinthVersion>> {
    let ids: Vec<ModrinthVersionId> = recorded.iter().map(|(_, id)| id.clone()).collect();
    let versions = fetch_versions(client, &ids).await?;

    Ok(recorded
        .iter()
        .filter_map(|(url, id)| {
            let version = versions.iter().find(|version| version.id == *id)?;

            Some(((*url).to_owned(), version.clone()))
        })
        .collect())
}

async fn versions_of_contents(
    client: &ModrinthClient,
    downloads: &[&Download],
) -> Result<HashMap<String, ModrinthVersion>> {
    let mut unasked = downloads.to_vec();
    let mut found = HashMap::new();

    for (checksum, algorithm) in [
        (ChecksumAlgorithm::Sha512, ModrinthHashAlgorithm::Sha512),
        (ChecksumAlgorithm::Sha1, ModrinthHashAlgorithm::Sha1),
    ] {
        let (asked, rest): (Vec<&Download>, Vec<&Download>) = unasked
            .into_iter()
            .partition(|download| download.checksums.get(checksum).is_some());
        unasked = rest;
        if asked.is_empty() {
            continue;
        }

        let hashes: Vec<String> = asked
            .iter()
            .filter_map(|download| Some(download.checksums.get(checksum)?.to_owned()))
            .collect();
        let versions = client.versions_of_files(&hashes, algorithm).await?;
        found.extend(asked.into_iter().filter_map(|download| {
            let version = versions.get(download.checksums.get(checksum)?)?;

            Some((download.url.clone(), version.clone()))
        }));
    }

    Ok(found)
}
