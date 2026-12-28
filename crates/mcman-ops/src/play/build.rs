use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use mcman_io::{
    fs::{canonicalize_if_exists, create_directory, metadata_if_exists, remove_file_if_exists},
    location::Location,
    relative_path::RelativePath,
};
use mcman_output::TaskReporter;
use miette::Result;

use crate::{
    broken::BrokenEntries,
    context::AppContext,
    install::{
        self, load_installed, write_installed, Blacklist, HashedFile, InstalledTarget, LocalFolder,
        PathContent, Replaceable,
    },
    package_cache::{ObjectFile, TargetPackages},
    play::{OwnFiles, OwnFilesAnswer, PlayRequest, MODS},
    project::{
        locked_target,
        target_files::{needed_packages, overwritten_paths},
        update_lockfile, Project,
    },
    pull::{
        addon_folder, deleted_files_the_pack_renamed, files_of_the_pack, open_jar, ChangeCache,
    },
    resolve::LockfileReuse,
    target_file::TargetFile,
};

pub enum BuildOutcome {
    AskAboutOwnFiles(OwnFiles),
    WouldUndoChanges,
    Built { backup: Option<PathBuf> },
}

pub async fn build_into_instance(
    ctx: &AppContext,
    project: &Project,
    request: &PlayRequest<'_>,
    cache: &ChangeCache,
    reporter: &TaskReporter,
) -> Result<BuildOutcome> {
    let PlayRequest {
        target,
        listed,
        answers,
    } = *request;
    let instance = &listed.instance;
    let (mut files, mut overwritten) = files_of(ctx, project, target, reporter).await?;

    let game = instance.game_folder();
    create_directory(&game).await?;
    let game = canonicalize_if_exists(&game).await?.unwrap_or(game);
    let mut installed = load_installed(&project.manifest_path).await?;
    let previous = match installed.instance_build(&game) {
        Some(build) if is_still_there(build).await? => Some(build.clone()),
        _ => None,
    };

    let mut backup = None;
    if previous.is_none() {
        let own = OwnFiles::find(&game, &files).await?;
        if !own.is_empty() {
            match answers.own_files {
                None => return Ok(BuildOutcome::AskAboutOwnFiles(own)),
                Some(OwnFilesAnswer::Keep) => overwritten.retain(|path| !own.contains(path)),
                Some(OwnFilesAnswer::Replace) => {
                    backup = Some(own.move_to_backup(&game, instance).await?);
                }
            }
        }
    }
    let recorded: &[ObjectFile] = previous.as_ref().map_or(&[], |build| &build.files);
    let left_out_for_own_mods =
        leave_out_mods_the_player_has(ctx, &game, &mut files, recorded, cache).await?;

    let replaceable = Replaceable {
        recorded,
        overwritten: &overwritten,
    };
    if !answers.build_over_changes
        && would_undo_changes(ctx, &game, &files, replaceable, cache).await?
    {
        return Ok(BuildOutcome::WouldUndoChanges);
    }

    let files_before_first_build = match &previous {
        Some(previous) => previous.files_before_first_build.clone(),
        None => hashed_files(&game, cache).await?,
    };
    let build = InstalledTarget {
        name: target.to_owned(),
        root: game.clone(),
        files,
        files_before_first_build,
        left_out_for_own_mods,
    };
    Blacklist::new(project.directory(), &project.manifest_path)
        .await?
        .check(&build)
        .await?;
    let task = reporter.task("Building");
    if let Some(previous) = &previous {
        let stale = previous.files_not_in(&build);
        install::remove_files(target, &game, &stale, &task).await?;
        for entry in instance.index_entries_of_gone_mods(stale.iter().map(|file| &file.path))? {
            remove_file_if_exists(&game.join(entry)).await?;
        }
    }
    let folder = LocalFolder {
        root: &game,
        seen: &cache.files,
    };
    let replaceable = Replaceable {
        recorded,
        overwritten: &overwritten,
    };
    install::copy_files(ctx, &build, &folder, replaceable, &task).await?;
    installed.set_instance_build(build);
    write_installed(&project.manifest_path, &installed).await?;

    Ok(BuildOutcome::Built { backup })
}

async fn files_of(
    ctx: &AppContext,
    project: &Project,
    target: &str,
    reporter: &TaskReporter,
) -> Result<(Vec<ObjectFile>, HashSet<RelativePath>)> {
    let lockfile = update_lockfile(ctx, project, &LockfileReuse::Prefer, reporter)
        .await?
        .lockfile_unless_broken(target)?;
    let locked = locked_target(&lockfile, target)?;
    let listed = [(target, needed_packages(locked))];
    let packages = TargetPackages {
        manifest: Location::Path(project.manifest_path.clone()),
        targets: &listed,
        target_count: 1,
    };
    let mut broken = BrokenEntries::default();
    let cached = packages.cache(ctx, |_| true, reporter, &mut broken).await;
    broken.into_first_result()?;

    let target_files = TargetFile::of_target(locked, &cached)?;
    let files = target_files
        .iter()
        .map(TargetFile::cached_at_path)
        .collect::<Result<_>>()?;

    Ok((files, overwritten_paths(locked, &target_files)))
}

async fn hashed_files(game: &Path, cache: &ChangeCache) -> Result<Vec<HashedFile>> {
    let mut files = Vec::new();
    for path in files_of_the_pack(game, Vec::new()).await? {
        if let PathContent::File { key, .. } = cache.content(&game.join(&path)).await? {
            files.push(HashedFile { path, key });
        }
    }

    Ok(files)
}

async fn is_still_there(build: &InstalledTarget) -> Result<bool> {
    for file in &build.files {
        if metadata_if_exists(&build.root.join(&file.path))
            .await?
            .is_some()
        {
            return Ok(true);
        }
    }

    Ok(build.files.is_empty())
}

async fn leave_out_mods_the_player_has(
    ctx: &AppContext,
    game: &Path,
    files: &mut Vec<ObjectFile>,
    recorded: &[ObjectFile],
    cache: &ChangeCache,
) -> Result<Vec<HashedFile>> {
    let known: HashSet<&RelativePath> = files
        .iter()
        .chain(recorded)
        .map(|file| &file.path)
        .collect();
    let mut theirs = HashSet::new();
    for path in jars_in_mods(game)? {
        if known.contains(&path) {
            continue;
        }
        let PathContent::File { key, .. } = cache.content(&game.join(&path)).await? else {
            continue;
        };
        let jar = || open_jar(&game.join(&path));
        theirs.extend(cache.jar_contents(&key, jar).await?.mod_ids);
    }
    if theirs.is_empty() {
        return Ok(Vec::new());
    }

    let mut kept = Vec::new();
    let mut left_out = Vec::new();
    for file in std::mem::take(files) {
        let is_theirs = if is_mod_jar(&file.path) {
            let jar = || Ok(ctx.store.objects().open(&file.object.key)?);
            let contents = cache.jar_contents(&file.object.key, jar).await?;
            contents.mod_ids.iter().any(|id| theirs.contains(id))
        } else {
            false
        };
        if is_theirs {
            left_out.push(HashedFile {
                path: file.path,
                key: file.object.key,
            });
        } else {
            kept.push(file);
        }
    }
    *files = kept;

    Ok(left_out)
}

fn jars_in_mods(game: &Path) -> Result<Vec<RelativePath>> {
    let Ok(entries) = std::fs::read_dir(game.join(MODS)) else {
        return Ok(Vec::new());
    };
    let mut jars = Vec::new();
    for entry in entries.flatten() {
        if let Some(name) = entry.file_name().to_str() {
            let path = RelativePath::parse(&format!("{MODS}/{name}"))?;
            if is_mod_jar(&path) {
                jars.push(path);
            }
        }
    }

    Ok(jars)
}

fn is_mod_jar(path: &RelativePath) -> bool {
    addon_folder(path).is_some_and(|folder| folder.as_path() == Path::new(MODS))
}

async fn would_undo_changes(
    ctx: &AppContext,
    game: &Path,
    files: &[ObjectFile],
    replaceable: Replaceable<'_>,
    cache: &ChangeCache,
) -> Result<bool> {
    let Replaceable {
        recorded,
        overwritten,
    } = replaceable;
    let next: HashMap<&RelativePath, &ObjectFile> =
        files.iter().map(|file| (&file.path, file)).collect();

    for before in recorded {
        let Some(after) = next.get(&before.path) else {
            continue;
        };
        match cache.content(&game.join(&before.path)).await? {
            PathContent::Missing => return Ok(true),
            PathContent::File { key, .. }
                if overwritten.contains(&before.path)
                    && key != before.object.key
                    && key != after.object.key =>
            {
                return Ok(true)
            }
            _ => {}
        }
    }
    let next_build = files.iter().map(|file| (&file.path, &file.object.key));
    let renamed = deleted_files_the_pack_renamed(ctx, cache, game, recorded, next_build).await?;

    Ok(!renamed.is_empty())
}
