use std::{collections::HashMap, fs::File, io::BufReader, path::PathBuf};

use mcman_api::modrinth::{
    ModrinthFile, ModrinthHashAlgorithm, ModrinthProject, ModrinthProjectId, ModrinthVersion,
};
use mcman_edit::ReleaseFile;
use mcman_io::{
    checksum::{ChecksumAlgorithm, ChecksumHasher},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonSource},
    platform::Platform,
    project_kind::ProjectKind,
};
use mcman_store::ObjectKey;
use mcman_types::Side;
use miette::{miette, IntoDiagnostic, Result};

use mcman_check::jar::Jar;
use mcman_resolve::{context::AppContext, modrinth_projects::fetch_projects};

#[derive(Clone)]
pub struct IdentifiedJar {
    pub mod_ids: Vec<String>,
    pub declared_name: Option<String>,
    pub declared_version: Option<String>,
    pub declared_side: Option<Side>,
    pub on_modrinth: Option<OnModrinth>,
}

#[derive(Clone)]
pub struct OnModrinth {
    pub project: ModrinthProject,
    pub version: ModrinthVersion,
    pub sha1: String,
}

impl IdentifiedJar {
    pub async fn read(file: File) -> Result<Self> {
        tokio::task::spawn_blocking(move || {
            let jar = Jar::read(BufReader::new(file));
            let declared = jar.declared.iter().flat_map(|(_, mods)| mods);
            let first = declared.clone().next();
            let name = first.map(|metadata| metadata.name.clone());
            let version = first.map(|metadata| metadata.version.clone());
            let mut mod_ids: Vec<String> = declared
                .clone()
                .map(|metadata| metadata.id.clone())
                .collect();
            mod_ids.sort();
            mod_ids.dedup();
            let mut sides = declared.map(|metadata| metadata.runs_on);
            let side = sides
                .next()
                .filter(|first| *first != Side::Both && sides.all(|side| side == *first));

            Self {
                mod_ids,
                declared_name: name.filter(|name| !name.is_empty()),
                declared_version: version.filter(|version| !version.is_empty()),
                declared_side: side,
                on_modrinth: None,
            }
        })
        .await
        .into_diagnostic()
    }

    pub fn title(&self) -> Option<&str> {
        match &self.on_modrinth {
            Some(found) => Some(&found.project.title),
            None => self.declared_name.as_deref(),
        }
    }

    pub fn version(&self) -> Option<&str> {
        match &self.on_modrinth {
            Some(found) => Some(&found.version.version_number),
            None => self.declared_version.as_deref(),
        }
    }

    pub fn side(&self) -> Option<Side> {
        match &self.on_modrinth {
            Some(found) => found.project.side().filter(|side| *side != Side::Both),
            None => self.declared_side,
        }
    }

    pub fn project_id(&self) -> Option<&ModrinthProjectId> {
        self.on_modrinth.as_ref().map(|found| &found.project.id)
    }

    pub fn is_same_project_as(&self, other: &Self) -> bool {
        self.project_id().is_some() && self.project_id() == other.project_id()
    }

    pub fn shares_a_mod_id_with(&self, other: &Self) -> bool {
        self.mod_ids.iter().any(|id| other.mod_ids.contains(id))
    }

    pub fn is_same_addon_as(&self, other: &Self) -> bool {
        self.is_same_project_as(other) || self.shares_a_mod_id_with(other)
    }
}

impl OnModrinth {
    fn file(&self) -> Option<&ModrinthFile> {
        self.version
            .files
            .iter()
            .find(|file| file.hashes.sha1 == self.sha1)
    }

    pub fn release(&self) -> Option<ReleaseFile> {
        let file = self.file()?;

        Some(ReleaseFile {
            version_id: self.version.id.to_string(),
            version_number: self.version.version_number.clone(),
            file_name: file.filename.clone(),
            url: file.url.clone(),
            sha512: file.hashes.sha512.clone(),
            sha1: file.hashes.sha1.clone(),
            size: Some(file.size),
        })
    }

    pub fn addon_for(
        &self,
        directory: &RelativePath,
        platforms: &[Platform],
    ) -> Option<AddonSource> {
        let file = self.file()?;
        let wanted = ProjectKind::loaders_fitting_folder(
            &directory.to_string(),
            &Platform::loaders(platforms),
        );
        let is_offered = wanted.is_empty()
            || self
                .version
                .loaders
                .iter()
                .any(|loader| wanted.contains(loader));

        Some(AddonSource::Modrinth(ModrinthAddon {
            id: self.project.slug.clone(),
            version: Some(self.version.id.to_string()),
            channel: None,
            loader: if is_offered {
                None
            } else {
                self.version.loaders.first().cloned()
            },
            files: if file.primary || self.version.files.len() == 1 {
                Vec::new()
            } else {
                vec![file.filename.clone()]
            },
        }))
    }
}

pub async fn on_modrinth(
    ctx: &AppContext,
    files: &[(ObjectKey, PathBuf)],
) -> Result<HashMap<ObjectKey, OnModrinth>> {
    if files.is_empty() {
        return Ok(HashMap::new());
    }

    let mut hashes = Vec::new();
    for (key, path) in files {
        let checksums = ChecksumHasher::new([ChecksumAlgorithm::Sha1])
            .digest_file(path)
            .await?;
        let sha1 = checksums
            .get(ChecksumAlgorithm::Sha1)
            .ok_or_else(|| miette!("no sha1 of `{}`", path.display()))?;
        hashes.push((key.clone(), sha1.to_owned()));
    }

    let client = ctx.modrinth();
    let asked: Vec<String> = hashes.iter().map(|(_, sha1)| sha1.clone()).collect();
    let versions = client
        .versions_of_files(&asked, ModrinthHashAlgorithm::Sha1)
        .await?;
    let mut ids: Vec<ModrinthProjectId> = versions
        .values()
        .map(|version| version.project_id.clone())
        .collect();
    ids.sort_by(|first, second| first.0.cmp(&second.0));
    ids.dedup();
    let projects = fetch_projects(&client, &ids).await?;

    Ok(hashes
        .into_iter()
        .filter_map(|(key, sha1)| {
            let version = versions.get(&sha1)?.clone();
            let project = projects
                .iter()
                .find(|project| project.id == version.project_id)?
                .clone();
            let found = OnModrinth {
                project,
                version,
                sha1,
            };

            Some((key, found))
        })
        .collect())
}
