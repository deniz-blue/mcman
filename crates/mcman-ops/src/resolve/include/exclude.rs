use std::collections::{BTreeSet, HashMap};

use glob::Pattern;
use mcman_api::{
    curseforge::CurseForgeClient,
    modrinth::{ModrinthHashAlgorithm, ModrinthProjectId},
};
use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_model::{
    manifest::{Exclude, IncludeKind},
    package::{source::PinnedInput, ResolvedPackage},
};

use crate::{
    context::AppContext,
    resolve::{addon::curseforge::find_project, ProviderError},
};

enum Excluded {
    Modrinth(String),
    CurseForge(u64),
    Files(Pattern),
}

struct FileOfThePack<'a> {
    path: &'a RelativePath,
    modrinth_project: Option<&'a str>,
    curseforge_project: Option<u64>,
}

impl Excluded {
    async fn of(ctx: &AppContext, exclude: &Exclude) -> Result<Self, ProviderError> {
        Ok(match exclude {
            Exclude::Modrinth(project) => {
                let found = ctx
                    .modrinth_projects
                    .project(&ctx.modrinth(), &ModrinthProjectId(project.clone()))
                    .await?
                    .ok_or_else(|| ProviderError::NotFound {
                        kind: "Modrinth project",
                        name: project.clone(),
                    })?;

                Self::Modrinth(found.id.to_string())
            }
            Exclude::CurseForge(project) => {
                let api_key = ctx.credentials.curseforge_api_key.as_ref().ok_or_else(|| {
                    ProviderError::NoCurseForgeKey {
                        name: project.clone(),
                    }
                })?;
                let client = CurseForgeClient::with_base_url(
                    ctx.http.clone(),
                    &ctx.api_urls.curseforge,
                    api_key,
                );

                Self::CurseForge(find_project(&client, project).await?.id)
            }
            Exclude::File(pattern) => Self::Files(Pattern::new(pattern).map_err(|source| {
                ProviderError::InvalidPattern {
                    pattern: pattern.clone(),
                    source,
                }
            })?),
        })
    }

    fn matches(&self, file: &FileOfThePack<'_>) -> bool {
        match self {
            Self::Modrinth(project) => file.modrinth_project == Some(project.as_str()),
            Self::CurseForge(project) => file.curseforge_project == Some(*project),
            Self::Files(pattern) => pattern.matches(&file.path.to_string()),
        }
    }
}

struct Exclusion {
    excluded: Vec<Excluded>,
    matched: BTreeSet<usize>,
}

impl Exclusion {
    fn leaves_out(&mut self, file: FileOfThePack<'_>) -> bool {
        let mut is_left_out = false;

        for (index, excluded) in self.excluded.iter().enumerate() {
            if excluded.matches(&file) {
                self.matched.insert(index);
                is_left_out = true;
            }
        }

        is_left_out
    }
}

pub(super) async fn leave_out(
    ctx: &AppContext,
    kind: IncludeKind,
    mut packages: Vec<ResolvedPackage>,
    excludes: &[Exclude],
) -> Result<Vec<ResolvedPackage>, ProviderError> {
    let mut excluded = Vec::with_capacity(excludes.len());
    for exclude in excludes {
        excluded.push(Excluded::of(ctx, exclude).await?);
    }

    let names_modrinth_projects = excluded
        .iter()
        .any(|excluded| matches!(excluded, Excluded::Modrinth(_)));
    let projects_by_hash = match kind == IncludeKind::Mrpack && names_modrinth_projects {
        true => modrinth_projects_by_hash(ctx, &packages).await?,
        false => HashMap::new(),
    };
    let mut exclusion = Exclusion {
        excluded,
        matched: BTreeSet::new(),
    };

    packages.retain_mut(|package| {
        let artifacts_before = package.recipe.artifacts.len();
        package.recipe.artifacts.retain(|artifact| {
            !exclusion.leaves_out(FileOfThePack {
                path: artifact.to.as_ref().unwrap_or(&artifact.from),
                modrinth_project: None,
                curseforge_project: None,
            })
        });
        let lost_every_artifact = artifacts_before > 0 && package.recipe.artifacts.is_empty();

        package.inputs.retain_mut(|input| match input {
            PinnedInput::Download(download) => {
                let by_hash = download
                    .checksums
                    .get(ChecksumAlgorithm::Sha512)
                    .and_then(|hash| projects_by_hash.get(hash));
                let listed = download.modrinth.as_ref().map(|origin| &origin.project_id);

                !exclusion.leaves_out(FileOfThePack {
                    path: &download.path,
                    modrinth_project: listed.or(by_hash).map(String::as_str),
                    curseforge_project: download
                        .curseforge
                        .as_ref()
                        .map(|origin| origin.project_id),
                })
            }
            PinnedInput::Folder(folder) => {
                folder.files.retain(|file| {
                    !exclusion.leaves_out(FileOfThePack {
                        path: &file.destination,
                        modrinth_project: None,
                        curseforge_project: None,
                    })
                });

                !folder.files.is_empty()
            }
            PinnedInput::Archive(_) | PinnedInput::Git(_) | PinnedInput::Text(_) => true,
        });

        !lost_every_artifact && !package.inputs.is_empty()
    });

    match (0..excludes.len()).find(|index| !exclusion.matched.contains(index)) {
        Some(unmatched) => Err(ProviderError::ExcludedNothing {
            exclude: excludes[unmatched].to_string(),
        }),
        None => Ok(packages),
    }
}

async fn modrinth_projects_by_hash(
    ctx: &AppContext,
    packages: &[ResolvedPackage],
) -> Result<HashMap<String, String>, ProviderError> {
    let hashes: Vec<String> = packages
        .iter()
        .flat_map(ResolvedPackage::downloads)
        .filter_map(|download| download.checksums.get(ChecksumAlgorithm::Sha512))
        .map(str::to_owned)
        .collect();
    let versions = ctx
        .modrinth()
        .versions_of_files(&hashes, ModrinthHashAlgorithm::Sha512)
        .await?;

    Ok(versions
        .into_iter()
        .map(|(hash, version)| (hash, version.project_id.to_string()))
        .collect())
}
