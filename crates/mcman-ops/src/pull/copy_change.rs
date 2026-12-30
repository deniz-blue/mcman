use std::{collections::BTreeMap, path::Path};

use mcman_io::{fs::metadata, relative_path::RelativePath};
use mcman_store::StoredObject;
use miette::Result;
use similar::{DiffTag, TextDiff};

use crate::{
    context::AppContext,
    package_cache::object_file::ObjectFile,
    pull::{
        cache::ChangeCache,
        change::{Action, ByHandReason, Change, Event, NewUse, ProjectCopy},
        compare::ComparedFolder,
        folder::listed_under,
        target_in_project::TargetInProject,
    },
    resolve::declared::DeclaredSource,
};

const LARGEST_COMPARED_TEXT: u64 = 1024 * 1024;

pub async fn edit_change(
    ctx: &AppContext,
    cache: &ChangeCache,
    target: &TargetInProject<'_>,
    folder: &ComparedFolder<'_>,
    file: ObjectFile,
) -> Result<Change> {
    let next = &folder.next_build;
    let path = file.path.clone();
    let changed_lines = match next.files.get(&path) {
        Some(installed) => changed_lines(ctx, &installed.content, &folder.root.join(&path)).await?,
        None => None,
    };
    let by_hand = |reason| Change {
        changed_lines,
        ..Change::by_hand(&path, Event::Changed, reason)
    };
    let (Some(installed), Some(entry)) = (next.files.get(&path), next.entry_of(&path)) else {
        return Ok(by_hand(ByHandReason::InstalledByMcman));
    };
    let copy = match entry.project_path_of(&path) {
        Some(to) => ProjectCopy {
            file,
            to,
            is_declared: true,
            replaces: Some(installed.content.key.clone()),
        },
        None if matches!(entry.source, DeclaredSource::Include) => {
            target.copy_into_loose_files(cache, file).await?
        }
        None => {
            let entry = entry.written.name.clone();
            return Ok(by_hand(ByHandReason::InstalledFor { entry }));
        }
    };
    let is_conflict =
        folder.changed_since_last_build([&path]) || (!copy.is_declared && copy.overwrites());
    let is_picked_by_default =
        copy.is_declared && !is_conflict && installed.overwrite != Some(false);
    let also_reaches = target.also_reached(next, &copy);
    let action = Action::CopyToProject {
        copies: vec![copy],
        folder: None,
    };

    Ok(Change {
        changed_lines,
        is_conflict,
        also_reaches,
        is_picked_by_default,
        ..Change::new(&path, Event::Changed, action)
    })
}

pub async fn new_file_changes(
    cache: &ChangeCache,
    target: &TargetInProject<'_>,
    folder: &ComparedFolder<'_>,
    added: Vec<ObjectFile>,
) -> Result<Vec<Change>> {
    let mut listed: BTreeMap<RelativePath, Vec<ObjectFile>> = BTreeMap::new();
    for file in added {
        listed
            .entry(listed_under(&file.path))
            .or_default()
            .push(file);
    }

    let mut changes = Vec::new();
    for files in listed.into_values() {
        changes.push(new_file_change(cache, target, folder, files).await?);
    }

    Ok(changes)
}

pub async fn new_file_change(
    cache: &ChangeCache,
    target: &TargetInProject<'_>,
    folder: &ComparedFolder<'_>,
    files: Vec<ObjectFile>,
) -> Result<Change> {
    let next = &folder.next_build;
    let listed = listed_under(&files[0].path);
    let path = match files.as_slice() {
        [only] => only.path.to_string(),
        _ => format!("{listed}/"),
    };
    let paths: Vec<RelativePath> = files.iter().map(|file| file.path.clone()).collect();
    let none_is_covered = paths
        .iter()
        .all(|path| next.folder_entry_over(path).is_none());
    let new_folder = if files.len() > 1 && !listed.is_root() && none_is_covered {
        target.unused_folder(&listed).await?
    } else {
        None
    };
    let mut reached = Vec::new();
    let mut copies = Vec::new();

    for file in files {
        let declared = next
            .folder_entry_over(&file.path)
            .and_then(|entry| entry.project_path_of(&file.path));
        let copy = match (declared, &new_folder) {
            (Some(to), _) => ProjectCopy {
                is_declared: true,
                ..target.copy_to(cache, file, to).await?
            },
            (None, Some(new_folder)) => ProjectCopy {
                to: new_folder.join(inside(&file.path, listed.as_path())),
                file,
                is_declared: false,
                replaces: None,
            },
            (None, None) => target.copy_into_loose_files(cache, file).await?,
        };
        reached.extend(target.also_reached(next, &copy));
        copies.push(copy);
    }

    let also_reaches = target.in_manifest_order(&reached);
    let is_conflict = copies.iter().any(ProjectCopy::overwrites);
    let action = Action::CopyToProject {
        copies,
        folder: new_folder.map(|new_folder| NewUse::of_project_folder(listed.clone(), &new_folder)),
    };

    Ok(Change {
        display_name: path.clone(),
        path,
        files: paths,
        is_conflict,
        also_reaches,
        ..Change::new(&listed, Event::Added, action)
    })
}

fn inside<'a>(file: &'a RelativePath, folder: &Path) -> &'a Path {
    let file = file.as_path();

    file.strip_prefix(folder).unwrap_or(file)
}

async fn changed_lines(
    ctx: &AppContext,
    installed: &StoredObject,
    now: &Path,
) -> Result<Option<usize>> {
    let size = metadata(now).await?.len();
    if size.max(installed.size) > LARGEST_COMPARED_TEXT {
        return Ok(None);
    }
    let before = ctx.store.objects().open(&installed.key)?;
    let Ok(before) = std::io::read_to_string(before) else {
        return Ok(None);
    };
    let Ok(now) = std::fs::read_to_string(now) else {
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
