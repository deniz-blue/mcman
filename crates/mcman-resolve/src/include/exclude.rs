use std::collections::BTreeSet;

use glob::Pattern;
use mcman_api::modrinth::ModrinthProjectId;
use mcman_model::{
    addons::{curseforge::CurseForgeAddon, modrinth::ModrinthAddon, AddonSource},
    lockfile::{Entry, File},
    manifest::Exclude,
};

use crate::{context::AppContext, error::ProviderError, locking::LockKey};

/// The project a slug in an `exclude` stands for. CurseForge gives a slug to a project of each
/// kind, so the one the pack has is taken.
pub(super) async fn look_up(
    ctx: &AppContext,
    exclude: &Exclude,
    pack: &[File],
) -> Result<Entry, ProviderError> {
    let project = match exclude {
        Exclude::Modrinth(written) => {
            let found = ctx
                .modrinth_projects
                .project(&ctx.modrinth(), &ModrinthProjectId(written.clone()))
                .await?
                .ok_or_else(|| ProviderError::NotFound {
                    kind: "Modrinth project",
                    name: written.clone(),
                })?;

            Some(AddonSource::Modrinth(ModrinthAddon::new(
                found.id.to_string(),
                None,
            )))
        }
        Exclude::CurseForge(written) => {
            let client = ctx
                .curseforge()
                .ok_or_else(|| ProviderError::NoCurseForgeKey {
                    name: written.clone(),
                })?;
            let found = client.mods_with_slug(written).await?;
            let listed = |id: u64| {
                pack.iter()
                    .any(|file| curseforge_project(file) == Some(id.to_string().as_str()))
            };
            let chosen = found
                .iter()
                .find(|project| listed(project.id))
                .or_else(|| found.first())
                .ok_or_else(|| ProviderError::NotFound {
                    kind: "CurseForge project",
                    name: written.clone(),
                })?;

            Some(AddonSource::CurseForge(CurseForgeAddon {
                project: chosen.id.to_string(),
                version: None,
                channel: None,
            }))
        }
        Exclude::File(_) => None,
    };

    Ok(Entry {
        addon: project,
        ..Entry::default()
    })
}

fn curseforge_project(file: &File) -> Option<&str> {
    match &file.addon {
        Some(AddonSource::CurseForge(addon)) => Some(&addon.project),
        _ => None,
    }
}

enum Rule<'a> {
    Modrinth {
        written: &'a str,
        found: Option<&'a str>,
    },
    CurseForge {
        written: &'a str,
        found: Option<&'a str>,
    },
    Files(Pattern),
}

impl Rule<'_> {
    fn leaves_out(&self, file: &File) -> bool {
        let names = |project: &str, written: &str, found: &Option<&str>| {
            project == written || *found == Some(project)
        };

        match self {
            Self::Modrinth { written, found } => match &file.addon {
                Some(AddonSource::Modrinth(addon)) => names(&addon.id, written, found),
                _ => false,
            },
            Self::CurseForge { written, found } => {
                curseforge_project(file).is_some_and(|project| names(project, written, found))
            }
            Self::Files(pattern) => pattern.matches(&file.path.to_string()),
        }
    }
}

pub(crate) struct Exclusion<'a> {
    excludes: &'a [Exclude],
    rules: Vec<Rule<'a>>,
    matched: BTreeSet<usize>,
}

impl<'a> Exclusion<'a> {
    pub(crate) fn of(excludes: &'a [Exclude], locked: &'a Entry) -> Result<Self, ProviderError> {
        let found = |exclude: &Exclude| locked.input.get(&exclude.lock_key(&[]))?.addon.as_ref();
        let rules = excludes
            .iter()
            .map(|exclude| {
                Ok(match exclude {
                    Exclude::Modrinth(written) => Rule::Modrinth {
                        written,
                        found: match found(exclude) {
                            Some(AddonSource::Modrinth(addon)) => Some(addon.id.as_str()),
                            _ => None,
                        },
                    },
                    Exclude::CurseForge(written) => Rule::CurseForge {
                        written,
                        found: match found(exclude) {
                            Some(AddonSource::CurseForge(addon)) => Some(addon.project.as_str()),
                            _ => None,
                        },
                    },
                    Exclude::File(pattern) => {
                        Rule::Files(Pattern::new(pattern).map_err(|source| {
                            ProviderError::InvalidPattern {
                                pattern: pattern.clone(),
                                source,
                            }
                        })?)
                    }
                })
            })
            .collect::<Result<_, ProviderError>>()?;

        Ok(Self {
            excludes,
            rules,
            matched: BTreeSet::new(),
        })
    }

    pub(crate) fn leaves_out(&mut self, file: &File) -> bool {
        let mut is_left_out = false;

        for (index, rule) in self.rules.iter().enumerate() {
            if rule.leaves_out(file) {
                self.matched.insert(index);
                is_left_out = true;
            }
        }

        is_left_out
    }

    pub(crate) fn check_each_matched(&self) -> Result<(), ProviderError> {
        match (0..self.excludes.len()).find(|index| !self.matched.contains(index)) {
            Some(unmatched) => Err(ProviderError::ExcludedNothing {
                exclude: self.excludes[unmatched].to_string(),
            }),
            None => Ok(()),
        }
    }
}
