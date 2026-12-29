use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use mcman_edit::{kdl::KdlPack, Release};
use mcman_io::{
    fs::{canonicalize_if_exists, metadata},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{folder::FolderAddon, modrinth::ModrinthAddon, AddonSource},
    flat::FlatTarget,
    platform::Platform,
    project_kind::ProjectKind,
};
use mcman_store::{ObjectKey, StoredObject};
use mcman_types::Side;
use miette::Result;
use similar::{DiffTag, TextDiff};

use crate::{
    context::AppContext,
    install::{InstalledTarget, PathContent},
    project::{Project, LOOSE_FILES_FOLDERS},
    pull::{
        cache::{open_jar, ChangeCache},
        change::{Action, Change, Event, FolderFile, NewUse, ProjectCopy, WrittenEntry},
        folder::{addon_folder, listed_under},
        identify::{JarContents, OnModrinth},
        manifest::ManifestLayout,
        next_build::{BuildFile, Entry, NextBuild, Origin},
        renamed::deleted_files_the_pack_renamed,
    },
};

pub struct Planner<'a> {
    pub ctx: &'a AppContext,
    pub project: &'a Project,
    pub flat: &'a FlatTarget,
    pub platforms: &'a [Platform],
    pub next_build: NextBuild,
    pub record: &'a InstalledTarget,
    pub folder: PathBuf,
    pub layout: ManifestLayout,
    pub pack: KdlPack,
    pub cache: &'a ChangeCache,
}

const LARGEST_COMPARED_TEXT: u64 = 1024 * 1024;

struct Gone {
    deleted: RelativePath,
    in_next_build: RelativePath,
    is_disabled: bool,
}

#[derive(Default)]
struct Differences {
    gone: Vec<Gone>,
    edited: Vec<FolderFile>,
    added: Vec<FolderFile>,
}

struct NewJar<'a> {
    file: FolderFile,
    found: Option<&'a OnModrinth>,
    contents: JarContents,
}

impl NewJar<'_> {
    fn title(&self) -> Option<String> {
        self.found
            .map(|found| found.project.title.clone())
            .or_else(|| self.contents.name.clone())
    }

    fn version(&self) -> Option<String> {
        self.found
            .map(|found| found.version.version_number.clone())
            .or_else(|| self.contents.version.clone())
    }
}

#[derive(Default)]
struct Claimed {
    entries: HashSet<usize>,
    projects: HashMap<String, RelativePath>,
    mod_ids: HashMap<String, RelativePath>,
}

impl Planner<'_> {
    pub async fn changes(&self, new: Vec<RelativePath>) -> Result<Vec<Change>> {
        let Differences {
            gone,
            edited,
            added,
        } = self.differences(new).await?;
        let untouched: HashSet<RelativePath> = edited
            .iter()
            .chain(&added)
            .filter(|file| {
                self.record
                    .was_there_before_first_build(&file.path, &file.content.key)
            })
            .map(|file| file.path.clone())
            .collect();
        let is_addon = |file: &FolderFile| addon_folder(&file.path).is_some();
        let (mut jars, edited): (Vec<_>, Vec<_>) = edited
            .into_iter()
            .partition(|file| is_addon(file) && !self.is_own_file(&file.path));
        let (added_jars, added): (Vec<_>, Vec<_>) = added.into_iter().partition(is_addon);
        jars.extend(added_jars);

        let mut claimed = Claimed::default();
        let mut changes = self.jar_changes(jars, &mut claimed).await?;
        changes.extend(self.removals(gone, &claimed).await?);
        for file in edited {
            changes.push(self.edit(file).await?);
        }
        changes.extend(self.new_files(added).await?);
        for change in &mut changes {
            if change.files.iter().all(|file| untouched.contains(file)) {
                change.is_picked_by_default = false;
            }
        }
        changes.sort_by_key(|change| {
            (
                !change.is_picked_by_default,
                change.event,
                change.path.clone(),
            )
        });

        Ok(changes)
    }

    async fn differences(&self, new: Vec<RelativePath>) -> Result<Differences> {
        let mut found = Differences::default();

        for recorded in &self.record.files {
            let Some(installed) = self.next_build.files.get(&recorded.path) else {
                continue;
            };
            let path = self.folder.join(&recorded.path);
            match self.cache.content(&path).await? {
                PathContent::Missing => {
                    let gone = self.gone(&recorded.path, &recorded.path);
                    found.gone.push(gone);
                }
                PathContent::File { key, executable }
                    if key != recorded.object.key && key != installed.content.key =>
                {
                    let file = self.folder_file(&recorded.path, key, executable).await?;
                    found.edited.push(file);
                }
                _ => {}
            }
        }
        let next_build = self
            .next_build
            .files
            .iter()
            .map(|(path, file)| (path, &file.content.key));
        let renamed = deleted_files_the_pack_renamed(
            self.ctx,
            self.cache,
            &self.folder,
            &self.record.files,
            next_build,
        )
        .await?;
        found.gone.extend(
            renamed
                .iter()
                .map(|file| self.gone(&file.deleted, &file.in_next_build)),
        );
        for path in new {
            let PathContent::File { key, executable } =
                self.cache.content(&self.folder.join(&path)).await?
            else {
                continue;
            };
            let installed = self.next_build.files.get(&path);
            if installed.is_some_and(|installed| installed.content.key == key) {
                continue;
            }
            let file = self.folder_file(&path, key, executable).await?;
            match installed {
                Some(_) => found.edited.push(file),
                None => found.added.push(file),
            }
        }

        Ok(found)
    }

    fn gone(&self, deleted: &RelativePath, in_next_build: &RelativePath) -> Gone {
        let mut disabled = self.folder.join(deleted).into_os_string();
        disabled.push(".disabled");

        Gone {
            deleted: deleted.clone(),
            in_next_build: in_next_build.clone(),
            is_disabled: Path::new(&disabled).is_file(),
        }
    }

    async fn folder_file(
        &self,
        path: &RelativePath,
        key: ObjectKey,
        executable: bool,
    ) -> Result<FolderFile> {
        let size = metadata(&self.folder.join(path)).await?.len();

        Ok(FolderFile {
            path: path.clone(),
            content: StoredObject { key, size },
            executable,
        })
    }

    fn is_own_file(&self, path: &RelativePath) -> bool {
        matches!(
            self.next_build.entry_of(path).map(|entry| &entry.origin),
            Some(Origin::Use(AddonSource::File(_) | AddonSource::Folder(_)))
        )
    }

    async fn jar_changes(
        &self,
        jars: Vec<FolderFile>,
        claimed: &mut Claimed,
    ) -> Result<Vec<Change>> {
        let asked: Vec<(ObjectKey, PathBuf)> = jars
            .iter()
            .map(|jar| (jar.content.key.clone(), self.folder.join(&jar.path)))
            .collect();
        let listed = self.cache.on_modrinth(self.ctx, &asked).await?;
        let mut installed_ids = None;
        let mut changes = Vec::new();

        for jar in jars {
            let found = listed.get(&jar.content.key);
            let contents = self
                .cache
                .jar_contents(&jar.content.key, || open_jar(&self.folder.join(&jar.path)))
                .await?;
            let replaced = if let Some(path) = self.installed_as(&jar.path, found) {
                Some(path)
            } else {
                if installed_ids.is_none() {
                    installed_ids = Some(self.installed_mod_ids().await?);
                }
                installed_ids
                    .iter()
                    .flatten()
                    .find(|(path, ids)| {
                        addon_folder(path) == addon_folder(&jar.path)
                            && ids.iter().any(|id| contents.mod_ids.contains(id))
                    })
                    .map(|(path, _)| path.clone())
            };

            let jar = NewJar {
                file: jar,
                found,
                contents,
            };
            changes.push(match replaced {
                Some(old) => self.new_version(jar, &old, claimed).await?,
                None => self.added_jar(jar, claimed).await?,
            });
        }

        Ok(changes)
    }

    fn installed_as(
        &self,
        path: &RelativePath,
        found: Option<&OnModrinth>,
    ) -> Option<RelativePath> {
        if self.next_build.files.contains_key(path) {
            return Some(path.clone());
        }
        let project = &found?.project.id.0;

        self.next_build
            .files
            .iter()
            .filter(|(installed, _)| addon_folder(installed) == addon_folder(path))
            .find(|(_, file)| {
                file.modrinth
                    .as_ref()
                    .is_some_and(|origin| origin.project_id == *project)
            })
            .map(|(installed, _)| installed.clone())
    }

    async fn installed_mod_ids(&self) -> Result<BTreeMap<RelativePath, Vec<String>>> {
        let mut ids = BTreeMap::new();

        for (path, file) in &self.next_build.files {
            let is_jar = path.file_name().is_some_and(|name| name.ends_with(".jar"));
            if !is_jar || addon_folder(path).is_none() {
                continue;
            }
            ids.insert(
                path.clone(),
                self.stored_jar(&file.content.key).await?.mod_ids,
            );
        }

        Ok(ids)
    }

    async fn stored_jar(&self, key: &ObjectKey) -> Result<JarContents> {
        self.cache
            .jar_contents(key, || Ok(self.ctx.store.objects().open(key)?))
            .await
    }

    async fn new_version(
        &self,
        jar: NewJar<'_>,
        old: &RelativePath,
        claimed: &mut Claimed,
    ) -> Result<Change> {
        let installed = &self.next_build.files[old];
        let Some(index) = installed.entry else {
            return Ok(Change::by_hand(
                &jar.file.path,
                Event::NewVersion,
                format!("a new version of `{old}`, change it where it comes from"),
            ));
        };
        let entry = &self.next_build.entries[index];

        if installed.content.key == jar.file.content.key {
            claimed.entries.insert(index);
            let reason =
                format!("the same file as `{old}`, which mcman installs, so delete this one");

            return Ok(Change::by_hand(&jar.file.path, Event::Renamed, reason));
        }
        if !claimed.entries.insert(index) {
            let reason = format!("another version of `{}` is already listed", entry.name);

            return Ok(Change::by_hand(&jar.file.path, Event::Added, reason));
        }

        let action = self.new_version_action(&jar, installed, index).await?;
        let is_conflict = self.has_changed_in_project(self.next_build.files_of_entry(index));
        let takeable = !matches!(action, Action::ByHand { .. });

        Ok(Change {
            path: jar.file.path.to_string(),
            display_name: jar.title().unwrap_or_else(|| entry.name.clone()),
            new_version: jar.version(),
            changed_lines: None,
            files: vec![jar.file.path],
            event: Event::NewVersion,
            action,
            is_conflict: takeable && is_conflict,
            also_reaches: if takeable {
                entry.also_reaches.clone()
            } else {
                Vec::new()
            },
            is_picked_by_default: takeable && !is_conflict,
        })
    }

    async fn new_version_action(
        &self,
        jar: &NewJar<'_>,
        installed: &BuildFile,
        index: usize,
    ) -> Result<Action> {
        let entry = &self.next_build.entries[index];
        let reason = match &entry.origin {
            Origin::Use(AddonSource::Folder(folder)) => format!(
                "a new version of a file in `{}`, swap it there",
                folder.from.display()
            ),
            Origin::Use(source) if self.next_build.files_of_entry(index).count() == 1 => {
                return self.only_file_action(jar, source, installed, index).await;
            }
            Origin::Use(_) => format!(
                "a new version of one of the files of `{}`, change it there",
                entry.name
            ),
            Origin::Include => format!(
                "a new version of a file from `{}`, change it in that pack",
                entry.name
            ),
            Origin::Package => {
                format!("a new version of a file package `{}` makes", entry.name)
            }
        };

        Ok(Action::ByHand { reason })
    }

    async fn only_file_action(
        &self,
        jar: &NewJar<'_>,
        source: &AddonSource,
        installed: &BuildFile,
        index: usize,
    ) -> Result<Action> {
        let entry = &self.next_build.entries[index];
        let written = WrittenEntry {
            name: entry.name.clone(),
            span: entry.span,
        };
        let replaces = self.next_build.files_of_entry(index).cloned().collect();
        let same_project = jar.found.filter(|found| {
            installed
                .modrinth
                .as_ref()
                .is_some_and(|origin| origin.project_id == found.project.id.0)
        });

        Ok(match (source, same_project) {
            (AddonSource::Modrinth(addon), Some(found)) if addon.files.is_empty() => {
                match release_of(found) {
                    Some(release) => Action::SetVersion {
                        entry: written,
                        release,
                        file: jar.file.clone(),
                        replaces,
                    },
                    None => Action::ByHand {
                        reason: format!("a version of `{}` with no file", entry.name),
                    },
                }
            }
            _ => {
                let beside = match source {
                    AddonSource::File(file) => file.from.parent().map(Path::to_path_buf),
                    _ => None,
                };
                let directory = addon_folder(&jar.file.path).unwrap_or_default();
                let with = self
                    .new_use(&jar.file, directory, jar.found, beside)
                    .await?;

                Action::Replace {
                    entry: written,
                    with,
                    replaces,
                }
            }
        })
    }

    async fn added_jar(&self, jar: NewJar<'_>, claimed: &mut Claimed) -> Result<Change> {
        let NewJar {
            ref file,
            found,
            ref contents,
        } = jar;
        let project = found.map(|found| found.project.id.0.clone());
        let twin = project
            .as_ref()
            .and_then(|project| claimed.projects.get(project))
            .or_else(|| {
                contents
                    .mod_ids
                    .iter()
                    .find_map(|id| claimed.mod_ids.get(id))
            });
        if let Some(twin) = twin {
            let reason = format!("another copy of the mod in `{twin}`");

            return Ok(Change::by_hand(&file.path, Event::Added, reason));
        }
        if let Some(project) = project {
            claimed.projects.insert(project, file.path.clone());
        }
        for id in &contents.mod_ids {
            claimed.mod_ids.insert(id.clone(), file.path.clone());
        }

        let directory = addon_folder(&file.path).unwrap_or_default();
        if found.is_none() && self.copied_folder_over(&file.path).is_some() {
            return self.new_file_change(vec![jar.file], true).await;
        }
        let side = match found {
            Some(found) => found.side(),
            None => contents.side,
        };
        let mut added = self.new_use(file, directory.clone(), found, None).await?;
        added.side = side;
        let given = self.layout.side_given_to(
            &self.pack,
            &self.flat.target.name,
            self.flat.target.kind.side(),
            &added,
        );
        added.written_side = side.filter(|side| *side != given);
        let is_conflict = added.copy.as_ref().is_some_and(ProjectCopy::overwrites);

        Ok(Change {
            path: file.path.to_string(),
            display_name: jar.title().unwrap_or_else(|| file.path.to_string()),
            new_version: jar.version(),
            changed_lines: None,
            files: vec![jar.file.path],
            event: Event::Added,
            also_reaches: self.others_reached(&directory, side),
            action: Action::Add(added),
            is_conflict,
            is_picked_by_default: !is_conflict,
        })
    }

    async fn new_use(
        &self,
        jar: &FolderFile,
        directory: RelativePath,
        found: Option<&OnModrinth>,
        beside: Option<PathBuf>,
    ) -> Result<NewUse> {
        let source = found.and_then(|found| self.modrinth_source(found, &directory));
        if let Some(source) = source {
            return Ok(NewUse {
                source,
                directory,
                side: None,
                written_side: None,
                copy: None,
                file: Some(jar.clone()),
            });
        }

        let (to, replaces) = if let Some(beside) = beside {
            let to = beside.join(jar.path.without_parent());
            let replaces = self.project_content(&to).await?;
            (to, replaces)
        } else {
            let base = self.loose_files_folder(&self.others_reached(&directory, None));
            self.unused_destination(base, &jar.path, &jar.content.key)
                .await?
        };
        let mut added = NewUse::of_project_file(&jar.path, &to);
        added.copy = Some(ProjectCopy {
            file: jar.path.clone(),
            to,
            is_declared: false,
            content: jar.clone(),
            replaces,
        });

        Ok(added)
    }

    fn modrinth_source(&self, found: &OnModrinth, directory: &RelativePath) -> Option<AddonSource> {
        let file = file_of(found)?;
        let wanted = ProjectKind::loaders_fitting_folder(
            &directory.to_string(),
            &Platform::loaders(self.platforms),
        );
        let is_offered = wanted.is_empty()
            || found
                .version
                .loaders
                .iter()
                .any(|loader| wanted.contains(loader));

        Some(AddonSource::Modrinth(ModrinthAddon {
            id: found.project.slug.clone(),
            version: Some(found.version.id.to_string()),
            channel: None,
            loader: if is_offered {
                None
            } else {
                found.version.loaders.first().cloned()
            },
            files: if file.primary || found.version.files.len() == 1 {
                Vec::new()
            } else {
                vec![file.filename.clone()]
            },
        }))
    }

    async fn removals(&self, gone: Vec<Gone>, claimed: &Claimed) -> Result<Vec<Change>> {
        let mut by_entry: BTreeMap<usize, Vec<Gone>> = BTreeMap::new();
        let mut changes = Vec::new();

        for file in gone {
            match self.next_build.files[&file.in_next_build].entry {
                Some(index) if claimed.entries.contains(&index) => {}
                Some(index) => by_entry.entry(index).or_default().push(file),
                None => changes.push(Change::by_hand(
                    &file.deleted,
                    gone_event(file.is_disabled),
                    "take it out where it comes from".to_owned(),
                )),
            }
        }

        for (index, files) in by_entry {
            let entry = &self.next_build.entries[index];
            let installed = self.next_build.files_of_entry(index).count();
            let is_whole_line = files.len() == installed
                && matches!(&entry.origin, Origin::Use(source) if !matches!(source, AddonSource::Folder(_)));

            if !is_whole_line {
                changes.extend(files.iter().map(|file| {
                    let reason = entry.how_to_remove(&file.in_next_build);
                    Change::by_hand(&file.deleted, gone_event(file.is_disabled), reason)
                }));
                continue;
            }

            let is_conflict = self.has_changed_in_project(files.iter().map(|file| &file.deleted));
            let display_name = match addon_folder(&files[0].deleted) {
                Some(_) => {
                    let key = &self.next_build.files[&files[0].in_next_build].content.key;
                    self.stored_jar(key).await?.name
                }
                None => None,
            };
            let is_used_by_another_non_pack_target = self.any_non_pack_target(&entry.also_reaches);
            let disabled = files.iter().all(|file| file.is_disabled);
            changes.push(Change {
                path: files[0].deleted.to_string(),
                display_name: display_name.unwrap_or_else(|| entry.name.clone()),
                new_version: None,
                changed_lines: None,
                files: files.iter().map(|file| file.deleted.clone()).collect(),
                event: gone_event(disabled),
                action: Action::Remove {
                    entry: WrittenEntry {
                        name: entry.name.clone(),
                        span: entry.span,
                    },
                    is_used_by_another_non_pack_target,
                },
                is_conflict,
                also_reaches: entry.also_reaches.clone(),
                is_picked_by_default: !is_conflict && !is_used_by_another_non_pack_target,
            });
        }

        Ok(changes)
    }

    fn any_non_pack_target(&self, names: &[String]) -> bool {
        self.project
            .flat
            .targets
            .iter()
            .any(|flat| !flat.target.kind.is_pack() && names.contains(&flat.target.name))
    }

    async fn edit(&self, file: FolderFile) -> Result<Change> {
        let path = file.path.clone();
        let changed_lines = self.changed_lines(&path).await?;
        let by_hand = |reason: String| {
            Ok(Change {
                changed_lines,
                ..Change::by_hand(&path, Event::Changed, reason)
            })
        };
        let is_conflict = self.has_changed_in_project([&path]);
        let Some(installed) = self.next_build.files.get(&path) else {
            return by_hand("mcman installed it".to_owned());
        };
        let Some(entry) = self.next_build.entry_of(&path) else {
            return by_hand("mcman installed it".to_owned());
        };

        let Some((copy, also_reaches)) = self.copy_of_the_edit(file, entry, installed).await?
        else {
            return by_hand(format!("mcman installed it for `{}`", entry.name));
        };
        let is_conflict = is_conflict || (!copy.is_declared && copy.overwrites());
        let is_picked_by_default =
            copy.is_declared && !is_conflict && installed.overwrite != Some(false);

        Ok(Change {
            path: path.to_string(),
            display_name: path.to_string(),
            new_version: None,
            changed_lines,
            files: vec![path],
            event: Event::Changed,
            action: Action::CopyToProject {
                copies: vec![copy],
                folder: None,
            },
            is_conflict,
            also_reaches,
            is_picked_by_default,
        })
    }

    async fn copy_of_the_edit(
        &self,
        file: FolderFile,
        entry: &Entry,
        installed: &BuildFile,
    ) -> Result<Option<(ProjectCopy, Vec<String>)>> {
        let path = file.path.clone();
        let inside = path
            .as_path()
            .strip_prefix(entry.directory.as_path())
            .unwrap_or(path.as_path());
        let own = match &entry.origin {
            Origin::Use(AddonSource::File(addon)) => Some(addon.from.clone()),
            Origin::Use(AddonSource::Folder(addon)) => Some(addon.from.join(inside)),
            _ => None,
        };

        Ok(match (own, &entry.origin) {
            (Some(to), _) => {
                let copy = ProjectCopy {
                    file: path,
                    to,
                    is_declared: true,
                    content: file,
                    replaces: Some(installed.content.key.clone()),
                };

                Some((copy, entry.also_reaches.clone()))
            }
            (None, Origin::Include) => {
                let directory = path.parent().unwrap_or_default();
                let others = self.others_reached(&directory, None);
                let base = self.loose_files_folder(&others);
                let (to, replaces) = self
                    .unused_destination(base, &path, &file.content.key)
                    .await?;
                let copy = ProjectCopy {
                    file: path,
                    to,
                    is_declared: false,
                    content: file,
                    replaces,
                };

                Some((copy, others))
            }
            _ => None,
        })
    }

    async fn new_files(&self, added: Vec<FolderFile>) -> Result<Vec<Change>> {
        let mut folders: BTreeMap<RelativePath, Vec<FolderFile>> = BTreeMap::new();
        for file in added {
            folders
                .entry(listed_under(&file.path))
                .or_default()
                .push(file);
        }

        let mut changes = Vec::new();
        for files in folders.into_values() {
            changes.push(self.new_file_change(files, false).await?);
        }

        Ok(changes)
    }

    fn copied_folder_over(&self, path: &RelativePath) -> Option<(&Entry, &FolderAddon)> {
        self.next_build
            .entries
            .iter()
            .rev()
            .filter_map(|entry| match &entry.origin {
                Origin::Use(AddonSource::Folder(folder)) => Some((entry, folder)),
                _ => None,
            })
            .filter(|(entry, _)| path.as_path().starts_with(entry.directory.as_path()))
            .max_by_key(|(entry, _)| entry.directory.as_path().components().count())
    }

    async fn copy_of_the_new_file(
        &self,
        file: FolderFile,
        into_new_folder: Option<(&Path, &Path)>,
    ) -> Result<(ProjectCopy, Vec<String>)> {
        if let Some((entry, addon)) = self.copied_folder_over(&file.path) {
            let inside = file
                .path
                .as_path()
                .strip_prefix(entry.directory.as_path())
                .unwrap_or(file.path.as_path());
            let to = addon.from.join(inside);
            let copy = ProjectCopy {
                file: file.path.clone(),
                replaces: self.project_content(&to).await?,
                to,
                is_declared: true,
                content: file,
            };

            return Ok((copy, entry.also_reaches.clone()));
        }

        let directory = file.path.parent().unwrap_or_default();
        let others = self.others_reached(&directory, None);
        let (to, replaces) = if let Some((listed, from)) = into_new_folder {
            let inside = file
                .path
                .as_path()
                .strip_prefix(listed)
                .unwrap_or(file.path.as_path());
            (from.join(inside), None)
        } else {
            let base = self.loose_files_folder(&others);
            self.unused_destination(base, &file.path, &file.content.key)
                .await?
        };
        let copy = ProjectCopy {
            file: file.path.clone(),
            to,
            is_declared: false,
            content: file,
            replaces,
        };

        Ok((copy, others))
    }

    async fn new_file_change(&self, files: Vec<FolderFile>, is_picked: bool) -> Result<Change> {
        let listed = listed_under(&files[0].path);
        let path = match files.as_slice() {
            [only] => only.path.to_string(),
            _ => format!("{listed}/"),
        };
        let paths: Vec<RelativePath> = files.iter().map(|file| file.path.clone()).collect();
        let none_is_covered = paths
            .iter()
            .all(|path| self.copied_folder_over(path).is_none());
        let folder = if files.len() > 1 && !listed.is_root() && none_is_covered {
            self.unused_folder(&listed).await?
        } else {
            None
        };
        let mut reached = Vec::new();
        let mut copies = Vec::new();

        for file in files {
            let into = folder
                .as_ref()
                .map(|(from, _)| (listed.as_path(), from.as_path()));
            let (copy, others) = self.copy_of_the_new_file(file, into).await?;
            reached.extend(others);
            copies.push(copy);
        }

        let reached = self.in_manifest_order(&reached);
        let is_conflict = copies.iter().any(ProjectCopy::overwrites);

        Ok(Change {
            display_name: path.clone(),
            path,
            new_version: None,
            changed_lines: None,
            files: paths,
            event: Event::Added,
            action: Action::CopyToProject {
                copies,
                folder: folder.map(|(_, added)| added),
            },
            is_conflict,
            also_reaches: reached,
            is_picked_by_default: is_picked && !is_conflict,
        })
    }

    async fn unused_folder(&self, listed: &RelativePath) -> Result<Option<(PathBuf, NewUse)>> {
        let base = self.loose_files_folder(&self.others_reached(listed, None));
        let own = format!("{}-files", self.flat.target.name);

        for base in [base, own.as_str()] {
            let from = Path::new(base).join(listed);
            let there = canonicalize_if_exists(&self.project.directory().join(&from)).await?;
            if there.is_none() {
                let added = NewUse {
                    source: AddonSource::Folder(FolderAddon {
                        from: PathBuf::from(format!("./{}", from.display())),
                    }),
                    directory: listed.clone(),
                    side: None,
                    written_side: None,
                    copy: None,
                    file: None,
                };

                return Ok(Some((from, added)));
            }
        }

        Ok(None)
    }

    fn loose_files_folder(&self, others: &[String]) -> &'static str {
        let mut sides = self
            .project
            .flat
            .targets
            .iter()
            .filter(|flat| {
                flat.target.name == self.flat.target.name || others.contains(&flat.target.name)
            })
            .map(|flat| flat.target.kind.side());
        let only = sides
            .next()
            .filter(|first| sides.all(|side| side == *first));
        let [any, client, server] = LOOSE_FILES_FOLDERS;

        match only {
            Some(Side::Client) => client,
            Some(Side::Server) => server,
            _ => any,
        }
    }

    async fn unused_destination(
        &self,
        base: &str,
        file: &RelativePath,
        content: &ObjectKey,
    ) -> Result<(PathBuf, Option<ObjectKey>)> {
        let own = format!("{}-files", self.flat.target.name);
        let first = Path::new(base).join(file);

        for to in [first.clone(), Path::new(&own).join(file)] {
            let there = self.project_content(&to).await?;
            if there.as_ref().is_none_or(|key| key == content) {
                return Ok((to, there));
            }
        }
        let there = self.project_content(&first).await?;

        Ok((first, there))
    }

    async fn project_content(&self, path: &Path) -> Result<Option<ObjectKey>> {
        let path = self.project.directory().join(path);

        Ok(match self.cache.content(&path).await? {
            PathContent::File { key, .. } => Some(key),
            _ => None,
        })
    }

    async fn changed_lines(&self, path: &RelativePath) -> Result<Option<usize>> {
        let Some(installed) = self.next_build.files.get(path) else {
            return Ok(None);
        };
        let now = self.folder.join(path);
        let size = metadata(&now).await?.len();
        if size.max(installed.content.size) > LARGEST_COMPARED_TEXT {
            return Ok(None);
        }
        let before = self.ctx.store.objects().open(&installed.content.key)?;
        let Ok(before) = std::io::read_to_string(before) else {
            return Ok(None);
        };
        let Ok(now) = std::fs::read_to_string(&now) else {
            return Ok(None);
        };

        Ok(Some(
            TextDiff::from_lines(&before, &now)
                .ops()
                .iter()
                .filter(|op| op.tag() != DiffTag::Equal)
                .map(|op| op.old_range().len().max(op.new_range().len()))
                .sum(),
        ))
    }

    fn others_reached(&self, directory: &RelativePath, side: Option<Side>) -> Vec<String> {
        let target = &self.flat.target.name;
        let mut reached =
            self.layout
                .targets_getting(target, directory, side, self.flat.target.kind.side());
        reached.retain(|name| {
            self.project.flat.targets.iter().any(|flat| {
                flat.target.name == *name
                    && side.is_none_or(|side| side.overlaps(flat.target.kind.side()))
            })
        });

        self.in_manifest_order(&reached)
    }

    fn in_manifest_order(&self, names: &[String]) -> Vec<String> {
        self.project
            .flat
            .targets
            .iter()
            .map(|flat| &flat.target.name)
            .filter(|name| **name != self.flat.target.name && names.contains(name))
            .cloned()
            .collect()
    }

    fn has_changed_in_project<'p>(
        &self,
        files: impl IntoIterator<Item = &'p RelativePath>,
    ) -> bool {
        files.into_iter().any(|path| {
            let next = self.next_build.files.get(path);

            match (next, self.record.key_at_last_build(path)) {
                (Some(next), Some(key)) => next.content.key != *key,
                _ => true,
            }
        })
    }
}

fn gone_event(disabled: bool) -> Event {
    if disabled {
        Event::Disabled
    } else {
        Event::Removed
    }
}

fn file_of(found: &OnModrinth) -> Option<&mcman_api::modrinth::ModrinthFile> {
    found
        .version
        .files
        .iter()
        .find(|file| file.hashes.sha1 == found.sha1)
}

fn release_of(found: &OnModrinth) -> Option<Release> {
    let file = file_of(found)?;

    Some(Release {
        version_id: found.version.id.to_string(),
        version_number: found.version.version_number.clone(),
        file_name: file.filename.clone(),
        url: file.url.clone(),
        sha512: file.hashes.sha512.clone(),
        sha1: file.hashes.sha1.clone(),
        size: Some(file.size),
    })
}

impl Entry {
    fn how_to_remove(&self, path: &RelativePath) -> String {
        match &self.origin {
            Origin::Use(AddonSource::Folder(folder)) => {
                let inside = path
                    .as_path()
                    .strip_prefix(self.directory.as_path())
                    .unwrap_or(path.as_path());

                format!(
                    "delete {} in the project",
                    folder.from.join(inside).display()
                )
            }
            Origin::Use(_) => format!(
                "`{}` also installs other files, so change it there",
                self.name
            ),
            Origin::Include => format!("comes from `{}`, take it out of that pack", self.name),
            Origin::Package => format!("package `{}` makes it", self.name),
        }
    }
}

impl Change {
    fn by_hand(path: &RelativePath, event: Event, reason: String) -> Self {
        Self {
            path: path.to_string(),
            display_name: path.to_string(),
            new_version: None,
            changed_lines: None,
            files: vec![path.clone()],
            event,
            action: Action::ByHand { reason },
            is_conflict: false,
            also_reaches: Vec::new(),
            is_picked_by_default: false,
        }
    }
}
