use std::collections::{BTreeSet, HashMap};

use glob::Pattern;
use mcman_api::{
    curseforge::CurseForgeMod,
    modrinth::{ModrinthHashAlgorithm, ModrinthProject, ModrinthProjectId},
};
use mcman_io::{checksum::ChecksumAlgorithm, relative_path::RelativePath};
use mcman_model::{
    addons::AddonSource,
    manifest::{Exclude, PackFormat},
    package::{source::PinnedInput, ResolvedPackage},
};

use crate::{context::AppContext, error::ProviderError};

enum Excluded {
    Modrinth(Box<ModrinthProject>),
    CurseForge(Vec<CurseForgeMod>),
    Files(Pattern),
}

struct FileOfThePack<'a> {
    path: &'a RelativePath,
    modrinth_project: Option<&'a str>,
    curseforge_project: Option<&'a str>,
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

                Self::Modrinth(Box::new(found))
            }
            Exclude::CurseForge(project) => {
                let client = ctx
                    .curseforge()
                    .ok_or_else(|| ProviderError::NoCurseForgeKey {
                        name: project.clone(),
                    })?;

                let found = match project.parse() {
                    Ok(id) => client.mod_by_id(id).await?.into_iter().collect(),
                    Err(_) => client.mods_with_slug(project).await?,
                };
                if found.is_empty() {
                    return Err(ProviderError::NotFound {
                        kind: "CurseForge project",
                        name: project.clone(),
                    });
                }

                Self::CurseForge(found)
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
            Self::Modrinth(project) => file
                .modrinth_project
                .is_some_and(|named| named == project.id.as_str() || named == project.slug),
            Self::CurseForge(projects) => file.curseforge_project.is_some_and(|named| {
                projects
                    .iter()
                    .any(|project| named == project.slug || named.parse() == Ok(project.id))
            }),
            Self::Files(pattern) => pattern.matches(&file.path.to_string()),
        }
    }
}

struct Exclusion {
    excluded: Vec<Excluded>,
    matched: BTreeSet<usize>,
}

impl Exclusion {
    fn strip_excluded_from(
        &mut self,
        input: &mut PinnedInput,
        source: Option<&AddonSource>,
        projects_by_hash: &HashMap<String, String>,
    ) -> bool {
        match input {
            PinnedInput::Download(download) => {
                let by_hash = download
                    .checksum(ChecksumAlgorithm::Sha512)
                    .and_then(|hash| projects_by_hash.get(hash));
                let listed = if let Some(AddonSource::Modrinth(addon)) = source {
                    Some(&addon.id)
                } else {
                    None
                };
                let curseforge = if let Some(AddonSource::CurseForge(addon)) = source {
                    Some(addon.project.as_str())
                } else {
                    None
                };

                !self.note_exclusion_of(&FileOfThePack {
                    path: &download.path,
                    modrinth_project: listed.or(by_hash).map(String::as_str),
                    curseforge_project: curseforge,
                })
            }
            PinnedInput::Folder(folder) => {
                folder.files.retain(|file| {
                    !self.note_exclusion_of(&FileOfThePack {
                        path: &file.destination,
                        modrinth_project: None,
                        curseforge_project: None,
                    })
                });

                !folder.files.is_empty()
            }
            PinnedInput::Archive(_)
            | PinnedInput::Git(_)
            | PinnedInput::Text(_)
            | PinnedInput::Profile(_) => true,
        }
    }

    fn note_exclusion_of(&mut self, file: &FileOfThePack<'_>) -> bool {
        let mut is_excluded = false;

        for (index, excluded) in self.excluded.iter().enumerate() {
            if excluded.matches(file) {
                self.matched.insert(index);
                is_excluded = true;
            }
        }

        is_excluded
    }
}

pub(super) async fn leave_out(
    ctx: &AppContext,
    kind: PackFormat,
    mut packages: Vec<ResolvedPackage>,
    declared: &[Exclude],
) -> Result<Vec<ResolvedPackage>, ProviderError> {
    let mut excluded = Vec::with_capacity(declared.len());
    for exclude in declared {
        excluded.push(Excluded::of(ctx, exclude).await?);
    }

    let names_modrinth_projects = excluded
        .iter()
        .any(|excluded| matches!(excluded, Excluded::Modrinth(_)));
    let projects_by_hash = if kind == PackFormat::Mrpack && names_modrinth_projects {
        modrinth_projects_by_hash(ctx, &packages).await?
    } else {
        HashMap::new()
    };
    let mut exclusion = Exclusion {
        excluded,
        matched: BTreeSet::new(),
    };

    packages.retain_mut(|package| {
        let artifacts_before = package.recipe.artifacts.len();
        package.recipe.artifacts.retain(|artifact| {
            !exclusion.note_exclusion_of(&FileOfThePack {
                path: artifact.to.as_ref().unwrap_or(&artifact.from),
                modrinth_project: None,
                curseforge_project: None,
            })
        });
        let lost_every_artifact = artifacts_before > 0 && package.recipe.artifacts.is_empty();

        package.inputs.retain_mut(|input| {
            let source = package.source.as_ref();

            exclusion.strip_excluded_from(input, source, &projects_by_hash)
        });

        !lost_every_artifact && !package.inputs.is_empty()
    });

    match (0..declared.len()).find(|index| !exclusion.matched.contains(index)) {
        Some(unmatched) => Err(ProviderError::ExcludedNothing {
            exclude: declared[unmatched].to_string(),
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
        .filter_map(|download| download.checksum(ChecksumAlgorithm::Sha512))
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
