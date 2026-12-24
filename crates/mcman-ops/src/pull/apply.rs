use std::{cmp::Reverse, collections::BTreeMap};

use mcman_edit::kdl::KdlPack;
use mcman_io::{
    fs::{make_executable, read_text, write_atomically},
    relative_path::RelativePath,
};
use miette::{bail, IntoDiagnostic, Result, SourceSpan};

use crate::{
    context::AppContext,
    install::{InstalledTarget, PathContent},
    package_cache::ObjectFile,
    project::Project,
    pull::{
        change::{added_uses, Action, Change, FolderFile, NewUse, ProjectCopy},
        manifest::{add_use, remove_entry, replace_entry, set_version},
        save_record, FolderChanges,
    },
};

pub async fn apply_changes(
    ctx: &AppContext,
    project: &Project,
    found: &FolderChanges,
    taken: &[Change],
) -> Result<()> {
    if let Some(change) = taken.iter().find(|change| !change.can_be_taken()) {
        bail!("mcman can't take {change}");
    }
    if read_text(&project.manifest_path).await? != found.manifest {
        bail!("the manifest changed since the changes were listed, so pull again");
    }

    let copies: Vec<&ProjectCopy> = taken.iter().flat_map(copies_of).collect();
    for copy in &copies {
        check_unchanged(project, found, copy).await?;
    }
    let manifest = edited_manifest(project, found, taken)?;
    for copy in &copies {
        write_copy(ctx, project, found, copy).await?;
    }
    if manifest != found.manifest {
        write_atomically(&project.manifest_path, manifest.as_bytes()).await?;
    }

    save_record(project, record_after(found, taken), found.is_instance).await
}

fn copies_of(change: &Change) -> Vec<&ProjectCopy> {
    match &change.action {
        Action::CopyToProject { copies, .. } => copies.iter().collect(),
        Action::Add(added) | Action::Replace { with: added, .. } => added.copy.iter().collect(),
        Action::SetVersion { .. } | Action::Remove { .. } | Action::ByHand { .. } => Vec::new(),
    }
}

async fn check_unchanged(
    project: &Project,
    found: &FolderChanges,
    copy: &ProjectCopy,
) -> Result<()> {
    let wanted = &copy.content.content.key;
    let in_folder = PathContent::read(&found.folder.join(&copy.content.path)).await?;
    if !in_folder.holds(wanted) {
        bail!(
            "`{}` changed since the changes were listed, so pull again",
            copy.content.path
        );
    }

    let in_project = PathContent::read(&project.directory().join(&copy.to)).await?;
    let is_as_listed = match (&in_project, &copy.replaces) {
        (PathContent::Missing, None) => true,
        (held, replaces) => {
            held.holds(wanted) || replaces.as_ref().is_some_and(|key| held.holds(key))
        }
    };
    if !is_as_listed {
        bail!(
            "`{}` changed since the changes were listed, so pull again",
            copy.to.display()
        );
    }

    Ok(())
}

async fn write_copy(
    ctx: &AppContext,
    project: &Project,
    found: &FolderChanges,
    copy: &ProjectCopy,
) -> Result<()> {
    let source = found.folder.join(&copy.content.path);
    let stored = ctx.store.objects().put(&source).await?;
    if stored.key != copy.content.content.key {
        bail!("`{}` changed while it was copied", copy.content.path);
    }

    let destination = project.directory().join(&copy.to);
    ctx.store.objects().copy(&stored.key, &destination).await?;
    if copy.content.executable {
        make_executable(&destination).await?;
    }

    Ok(())
}

fn edited_manifest(project: &Project, found: &FolderChanges, taken: &[Change]) -> Result<String> {
    let mut pack = KdlPack::parse(
        project.manifest_path.clone(),
        found.target.clone(),
        found.manifest.clone(),
    )
    .into_diagnostic()?;

    let mut rewrites: Vec<(SourceSpan, &Action)> = taken
        .iter()
        .filter_map(|change| match &change.action {
            Action::SetVersion { entry, .. }
            | Action::Replace { entry, .. }
            | Action::Remove { entry, .. } => Some((entry.span, &change.action)),
            _ => None,
        })
        .collect();
    rewrites.sort_by_key(|(span, _)| Reverse(span.offset()));
    for (span, action) in rewrites {
        match action {
            Action::SetVersion { release, .. } => set_version(&mut pack, span, release)?,
            Action::Replace { with, .. } => replace_entry(&mut pack, span, with)?,
            _ => remove_entry(&mut pack, span)?,
        }
    }

    for change in taken {
        let added: Vec<NewUse> = match &change.action {
            Action::Add(added) => vec![added.clone()],
            Action::CopyToProject { copies, folder } => added_uses(copies, folder.as_ref()),
            _ => Vec::new(),
        };
        for new in &added {
            add_use(&mut pack, &found.target, found.target_side, new)?;
        }
    }

    Ok(pack.text().to_owned())
}

fn record_after(found: &FolderChanges, taken: &[Change]) -> InstalledTarget {
    let mut files: BTreeMap<RelativePath, Option<ObjectFile>> = BTreeMap::new();
    let record = |files: &mut BTreeMap<_, _>, file: &FolderFile| {
        let installed = ObjectFile {
            path: file.path.clone(),
            object: file.content.clone(),
            executable: file.executable,
        };
        files.insert(file.path.clone(), Some(installed));
    };
    let forget_gone = |files: &mut BTreeMap<_, _>, replaced: &[RelativePath]| {
        for path in replaced {
            if !found.folder.join(path).is_file() {
                files.entry(path.clone()).or_insert(None);
            }
        }
    };

    for change in taken {
        match &change.action {
            Action::Add(added) => {
                if let Some(file) = file_of(added) {
                    record(&mut files, file);
                }
            }
            Action::SetVersion { file, replaces, .. } => {
                forget_gone(&mut files, replaces);
                record(&mut files, file);
            }
            Action::Replace { with, replaces, .. } => {
                forget_gone(&mut files, replaces);
                if let Some(file) = file_of(with) {
                    record(&mut files, file);
                }
            }
            Action::Remove { .. } => {
                files.extend(change.files.iter().map(|path| (path.clone(), None)));
            }
            Action::CopyToProject { copies, .. } => {
                for copy in copies {
                    record(&mut files, &copy.content);
                }
            }
            Action::ByHand { .. } => {}
        }
    }

    let mut after = found.record.clone();
    after.files.retain(|file| !files.contains_key(&file.path));
    after.files.extend(files.into_values().flatten());

    after
}

fn file_of(added: &NewUse) -> Option<&FolderFile> {
    added
        .file
        .as_ref()
        .or_else(|| added.copy.as_ref().map(|copy| &copy.content))
}
