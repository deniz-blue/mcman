use std::collections::BTreeMap;

use reqwest_middleware::ClientWithMiddleware;

use crate::{
    addons::modrinth::ModrinthAddon,
    api::modrinth::{
        ModrinthClient, ModrinthFile, ModrinthProjectId, ModrinthVersion, ModrinthVersionQuery,
        ModrinthVersionType,
    },
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        relative_path::RelativePath,
    },
    output::TaskHandle,
    package::{source::download::Download, Package},
    platform::{minecraft::MinecraftPlatform, Platform},
    resolve::{
        addon::AddonResolver, satisfies::satisfies_as_written, ProviderError, Resolved, Satisfies,
        LATEST,
    },
};

pub struct Modrinth {
    client: ModrinthClient,
}

impl Modrinth {
    pub fn new(http: ClientWithMiddleware) -> Self {
        Self {
            client: ModrinthClient::new(http),
        }
    }
}

impl AddonResolver for Modrinth {
    type Addon = ModrinthAddon;

    async fn resolve(
        &self,
        addon: &ModrinthAddon,
        platforms: &[Platform],
        _parent: &TaskHandle,
    ) -> Result<Resolved<ModrinthAddon>, ProviderError> {
        if platforms.is_empty() {
            return Err(ProviderError::PlatformRequired);
        }

        let query = ModrinthVersionQuery {
            loaders: loaders_for(platforms),
            game_versions: MinecraftPlatform::version_in(platforms)
                .map(str::to_owned)
                .into_iter()
                .collect(),
            featured: None,
        };

        let versions = self
            .client
            .versions::<Vec<ModrinthVersion>>(&ModrinthProjectId(addon.id.clone()), &query)
            .await?
            .ok_or_else(|| ProviderError::NotFound {
                kind: "Modrinth project",
                name: addon.id.clone(),
            })?;

        let requested = addon.version.as_deref();
        let version =
            select_version(&versions, requested).ok_or(ProviderError::NoMatchingVersion {
                requested: requested.unwrap_or(LATEST).to_owned(),
            })?;
        let files = select_files(version, &addon.files)?;

        to_resolved(addon, version, &files)
    }
}

pub fn loaders_for(platforms: &[Platform]) -> Vec<String> {
    let mut loaders: Vec<String> = Vec::new();

    for platform in platforms {
        for name in platform.accepts() {
            if !loaders.iter().any(|loader| loader == name) {
                loaders.push((*name).to_owned());
            }
        }
    }

    loaders
}

impl Satisfies for ModrinthAddon {
    fn satisfies(&self, request: &Self) -> bool {
        let version = request
            .version
            .clone()
            .filter(|version| requested_version_type(Some(version)).is_none());

        satisfies_as_written(
            self,
            &ModrinthAddon {
                version,
                ..request.clone()
            },
        )
    }
}

pub fn select_version<'a>(
    versions: &'a [ModrinthVersion],
    requested: Option<&str>,
) -> Option<&'a ModrinthVersion> {
    match requested_version_type(requested) {
        Some(floor) => versions
            .iter()
            .find(|version| version.version_type.is_at_least(floor)),
        None => versions
            .iter()
            .find(|version| Some(version.version_number.as_str()) == requested),
    }
}

fn requested_version_type(requested: Option<&str>) -> Option<ModrinthVersionType> {
    match requested {
        None | Some(LATEST) => Some(ModrinthVersionType::Release),
        Some("beta") => Some(ModrinthVersionType::Beta),
        Some("alpha") => Some(ModrinthVersionType::Alpha),
        Some(_) => None,
    }
}

pub fn select_files<'a>(
    version: &'a ModrinthVersion,
    wanted: &[String],
) -> Result<Vec<&'a ModrinthFile>, ProviderError> {
    if wanted.is_empty() {
        return Ok(version.primary_file().into_iter().collect());
    }

    wanted
        .iter()
        .map(|name| {
            version
                .files
                .iter()
                .find(|file| &file.filename == name)
                .ok_or_else(|| ProviderError::NoSuchFile { file: name.clone() })
        })
        .collect()
}

pub fn to_resolved(
    addon: &ModrinthAddon,
    version: &ModrinthVersion,
    files: &[&ModrinthFile],
) -> Result<Resolved<ModrinthAddon>, ProviderError> {
    let resolved = ModrinthAddon {
        id: addon.id.clone(),
        version: Some(version.version_number.clone()),
        files: files.iter().map(|file| file.filename.clone()).collect(),
    };

    let downloads = files
        .iter()
        .map(|file| {
            let checksums = Checksums::try_from(BTreeMap::from([
                (ChecksumAlgorithm::Sha1, file.hashes.sha1.clone()),
                (ChecksumAlgorithm::Sha512, file.hashes.sha512.clone()),
            ]))?;

            Ok(Download {
                url: file.url.clone(),
                path: RelativePath::parse(&file.filename)?,
                checksums,
                size: Some(file.size),
            })
        })
        .collect::<Result<_, ProviderError>>()?;

    Ok(Resolved::new(resolved, Package::Downloads(downloads)))
}
