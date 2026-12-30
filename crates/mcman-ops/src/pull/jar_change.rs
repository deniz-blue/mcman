use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{Addon, AddonSource};
use mcman_store::ObjectKey;
use miette::Result;

use crate::{
    context::AppContext,
    package_cache::object_file::ObjectFile,
    pull::{
        cache::{open_jar, ChangeCache},
        change::{Action, ByHandReason, Change, Event, NewUse, ProjectCopy},
        compare::ComparedFolder,
        copy_change::new_file_change,
        folder::addon_folder,
        identify::{IdentifiedJar, OnModrinth},
        next_build::{BuildFile, NextBuild},
        target_in_project::TargetInProject,
    },
    resolve::declared::{DeclaredEntry, DeclaredSource},
};

pub struct ChangedJar {
    pub file: ObjectFile,
    pub jar: IdentifiedJar,
    pub replaces: Option<RelativePath>,
    pub earlier_twin: Option<RelativePath>,
}

impl ChangedJar {
    pub async fn pair(
        ctx: &AppContext,
        cache: &ChangeCache,
        folder: &ComparedFolder<'_>,
        files: Vec<ObjectFile>,
    ) -> Result<Vec<Self>> {
        let asked: Vec<(ObjectKey, PathBuf)> = files
            .iter()
            .map(|file| (file.object.key.clone(), folder.root.join(&file.path)))
            .collect();
        let listed = cache.on_modrinth(ctx, &asked).await?;
        let next = &folder.next_build;
        let mut installed = None;
        let mut jars: Vec<Self> = Vec::new();

        for file in files {
            let path = folder.root.join(&file.path);
            let mut jar = cache.jar(&file.object.key, || open_jar(&path)).await?;
            jar.on_modrinth = listed.get(&file.object.key).cloned();
            let mut replaces = next
                .installed_as(&file.path, jar.on_modrinth.as_ref())
                .cloned();
            if replaces.is_none() {
                if installed.is_none() {
                    installed = Some(installed_jars(ctx, cache, next).await?);
                }
                replaces = installed
                    .iter()
                    .flatten()
                    .find(|(path, other)| {
                        addon_folder(path) == addon_folder(&file.path)
                            && jar.shares_a_mod_id_with(other)
                    })
                    .map(|(path, _)| (*path).clone());
            }
            let twin = match &replaces {
                Some(old) => jars
                    .iter()
                    .find(|earlier| earlier.replaces_the_entry_of(next, old)),
                None => twin_among_additions(&jar, &jars),
            };
            let earlier_twin = twin.map(|twin| twin.file.path.clone());
            jars.push(Self {
                file,
                jar,
                replaces,
                earlier_twin,
            });
        }

        Ok(jars)
    }

    pub fn replaces_the_entry_of(&self, next_build: &NextBuild, installed: &RelativePath) -> bool {
        self.replaces
            .as_ref()
            .is_some_and(|replaced| next_build.is_same_entry(replaced, installed))
    }

    pub async fn into_change(
        self,
        cache: &ChangeCache,
        target: &TargetInProject<'_>,
        folder: &ComparedFolder<'_>,
    ) -> Result<Change> {
        match self.replaces.clone() {
            Some(old) => self.into_new_version(cache, target, folder, old).await,
            None => self.into_addition(cache, target, folder).await,
        }
    }

    async fn into_new_version(
        self,
        cache: &ChangeCache,
        target: &TargetInProject<'_>,
        folder: &ComparedFolder<'_>,
        old: RelativePath,
    ) -> Result<Change> {
        let next = &folder.next_build;
        let path = self.file.path.clone();
        let Some(entry) = next.entry_of(&old) else {
            let reason = ByHandReason::ComesFromNoLine { replaces: old };
            return Ok(Change::by_hand(&path, Event::NewVersion, reason));
        };
        if next.files[&old].content.key == self.file.object.key {
            let reason = ByHandReason::SameAsInstalled { installed: old };
            return Ok(Change::by_hand(&path, Event::Renamed, reason));
        }
        if self.earlier_twin.is_some() {
            let entry = entry.written.name.clone();
            let reason = ByHandReason::AnotherVersionListed { entry };
            return Ok(Change::by_hand(&path, Event::Added, reason));
        }

        let display_name = self.jar.title().unwrap_or(&entry.written.name).to_owned();
        let new_version = self.jar.version().map(str::to_owned);
        let action = self.into_version_action(cache, target, next, entry).await?;
        let is_conflict = folder.changed_since_last_build(next.files_of_same_entry(&old));
        let can_be_taken = !matches!(action, Action::ByHand { .. });
        let also_reaches = if can_be_taken {
            target.others_declaring(entry.written.span)
        } else {
            Vec::new()
        };

        Ok(Change {
            display_name,
            new_version,
            is_conflict: can_be_taken && is_conflict,
            also_reaches,
            is_picked_by_default: can_be_taken && !is_conflict,
            ..Change::new(&path, Event::NewVersion, action)
        })
    }

    async fn into_version_action(
        self,
        cache: &ChangeCache,
        target: &TargetInProject<'_>,
        next_build: &NextBuild<'_>,
        entry: &DeclaredEntry<'_>,
    ) -> Result<Action> {
        let old = self.replaces.as_ref();
        let installed = old.and_then(|old| next_build.files.get(old));
        let replaces: Vec<RelativePath> = old
            .into_iter()
            .flat_map(|old| next_build.files_of_same_entry(old))
            .cloned()
            .collect();
        let line = match entry.line_taking_a_new_version(replaces.len()) {
            Ok(line) => line,
            Err(reason) => return Ok(Action::ByHand { reason }),
        };
        let written = entry.written.clone();
        if let Some(found) = self.jar.release_of_line(line, installed) {
            return Ok(match found.release() {
                Some(release) => Action::SetVersion {
                    entry: written,
                    release,
                    file: self.file,
                    replaces,
                },
                None => Action::ByHand {
                    reason: ByHandReason::VersionWithoutFile {
                        entry: written.name,
                    },
                },
            });
        }
        let next_to = line.source.local_path().and_then(Path::parent);
        let with = self
            .into_new_use(cache, target, next_build, next_to)
            .await?;

        Ok(Action::Replace {
            entry: written,
            with,
            replaces,
        })
    }

    async fn into_addition(
        self,
        cache: &ChangeCache,
        target: &TargetInProject<'_>,
        folder: &ComparedFolder<'_>,
    ) -> Result<Change> {
        let path = self.file.path.clone();
        if let Some(twin) = self.earlier_twin {
            let reason = ByHandReason::AnotherCopy { of: twin };
            return Ok(Change::by_hand(&path, Event::Added, reason));
        }
        let next = &folder.next_build;
        if self.jar.on_modrinth.is_none() && next.folder_entry_over(&path).is_some() {
            let change = new_file_change(cache, target, folder, vec![self.file]).await?;

            return Ok(Change {
                is_picked_by_default: !change.is_conflict,
                ..change
            });
        }

        let directory = addon_folder(&path).unwrap_or_default();
        let side = self.jar.side();
        let title = self.jar.title().map(str::to_owned);
        let new_version = self.jar.version().map(str::to_owned);
        let mut added = self.into_new_use(cache, target, next, None).await?;
        added.side = side;
        added.written_side = target.written_side(&added);
        let is_conflict = added.copy.as_ref().is_some_and(ProjectCopy::overwrites);

        Ok(Change {
            display_name: title.unwrap_or_else(|| path.to_string()),
            new_version,
            also_reaches: target.others_reached(&directory, side),
            is_conflict,
            is_picked_by_default: !is_conflict,
            ..Change::new(&path, Event::Added, Action::Add(added))
        })
    }

    async fn into_new_use(
        self,
        cache: &ChangeCache,
        target: &TargetInProject<'_>,
        next_build: &NextBuild<'_>,
        next_to: Option<&Path>,
    ) -> Result<NewUse> {
        let directory = addon_folder(&self.file.path).unwrap_or_default();
        let source = self
            .jar
            .on_modrinth
            .as_ref()
            .and_then(|found| found.addon_for(&directory, next_build.platforms));
        if let Some(source) = source {
            return Ok(NewUse {
                file: Some(self.file),
                ..NewUse::new(source, directory)
            });
        }
        let copy = match next_to {
            Some(next_to) => {
                let to = next_to.join(self.file.path.without_parent());
                target.copy_to(cache, self.file, to).await?
            }
            None => target.copy_into_loose_files(cache, self.file).await?,
        };

        Ok(NewUse::of_copy(copy))
    }
}

impl<'a> DeclaredEntry<'a> {
    fn line_taking_a_new_version(&self, files: usize) -> Result<&'a Addon, ByHandReason> {
        let entry = || self.written.name.clone();

        match self.source {
            DeclaredSource::Use(line) => {
                if let AddonSource::Folder(folder) = &line.source {
                    Err(ByHandReason::NewVersionInFolder {
                        folder: folder.from.clone(),
                    })
                } else if files == 1 {
                    Ok(line)
                } else {
                    Err(ByHandReason::NewVersionOfOneFile { entry: entry() })
                }
            }
            DeclaredSource::Include => Err(ByHandReason::NewVersionFromInclude { entry: entry() }),
            DeclaredSource::Package => {
                Err(ByHandReason::NewVersionFromPackage { package: entry() })
            }
        }
    }
}

impl IdentifiedJar {
    fn release_of_line(&self, line: &Addon, installed: Option<&BuildFile>) -> Option<&OnModrinth> {
        let AddonSource::Modrinth(named) = &line.source else {
            return None;
        };
        if !named.files.is_empty() {
            return None;
        }
        let origin = installed?.modrinth.as_ref()?;

        self.on_modrinth
            .as_ref()
            .filter(|found| origin.project_id == found.project.id.0)
    }
}

fn twin_among_additions<'a>(
    jar: &IdentifiedJar,
    earlier: &'a [ChangedJar],
) -> Option<&'a ChangedJar> {
    let additions = || {
        earlier
            .iter()
            .filter(|other| other.replaces.is_none() && other.earlier_twin.is_none())
    };

    additions()
        .find(|other| jar.is_same_project_as(&other.jar))
        .or_else(|| {
            jar.mod_ids
                .iter()
                .find_map(|id| additions().find(|other| other.jar.mod_ids.contains(id)))
        })
}

async fn installed_jars<'a>(
    ctx: &AppContext,
    cache: &ChangeCache,
    next_build: &'a NextBuild<'_>,
) -> Result<BTreeMap<&'a RelativePath, IdentifiedJar>> {
    let mut jars = BTreeMap::new();

    for (path, file) in &next_build.files {
        let is_jar = path.file_name().is_some_and(|name| name.ends_with(".jar"));
        if !is_jar || addon_folder(path).is_none() {
            continue;
        }
        jars.insert(path, cache.installed_jar(ctx, &file.content.key).await?);
    }

    Ok(jars)
}
