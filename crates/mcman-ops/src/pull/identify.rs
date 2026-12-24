use std::{collections::HashMap, io::BufReader, path::PathBuf};

use mcman_api::modrinth::{
    ModrinthHashAlgorithm, ModrinthProject, ModrinthProjectId, ModrinthSideSupport, ModrinthVersion,
};
use mcman_io::checksum::{ChecksumAlgorithm, ChecksumHasher};
use mcman_store::ObjectKey;
use mcman_types::Side;
use miette::{miette, IntoDiagnostic, Result};

use crate::{check::jar::Jar, context::AppContext, resolve::fetch_projects};

#[derive(Clone)]
pub struct OnModrinth {
    pub project: ModrinthProject,
    pub version: ModrinthVersion,
    pub sha1: String,
}

impl OnModrinth {
    pub fn side(&self) -> Option<Side> {
        let unsupported = ModrinthSideSupport::Unsupported;

        match (
            self.project.client_side == unsupported,
            self.project.server_side == unsupported,
        ) {
            (true, false) => Some(Side::Server),
            (false, true) => Some(Side::Client),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct JarContents {
    pub mod_ids: Vec<String>,
    pub side: Option<Side>,
    pub name: Option<String>,
    pub version: Option<String>,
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

pub async fn jar_contents(file: std::fs::File) -> Result<JarContents> {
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

        JarContents {
            mod_ids,
            side,
            name: name.filter(|name| !name.is_empty()),
            version: version.filter(|version| !version.is_empty()),
        }
    })
    .await
    .into_diagnostic()
}
