use std::{cmp::Reverse, collections::BTreeMap};

use mcman_edit::{kdl::KdlPack, Edit, PackDocument};
use mcman_io::{
    fs::{make_executable, read_text, write_atomically},
    relative_path::RelativePath,
};
use miette::{bail, IntoDiagnostic, Result, SourceSpan};

use crate::{
    install::{installed::InstalledTarget, path_content::PathContent},
    pull::{
        change::{Change, ProjectCopy, PullAction},
        manifest::{add_use, entry_id, set_version},
        save_record, FolderChanges,
    },
};
use mcman_resolve::{
    context::AppContext, package_cache::object_file::ObjectFile, project::Project,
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

    let copies: Vec<&ProjectCopy> = taken
        .iter()
        .flat_map(|change| change.action.project_copies())
        .collect();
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

    save_record(project, record_after(found, taken), found.built.is_instance).await
}

async fn check_unchanged(
    project: &Project,
    found: &FolderChanges,
    copy: &ProjectCopy,
) -> Result<()> {
    let wanted = &copy.file.object.key;
    let in_folder = PathContent::read(&found.folder().join(&copy.file.path)).await?;
    if !in_folder.holds(wanted) {
        bail!(
            "`{}` changed since the changes were listed, so pull again",
            copy.file.path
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
    let source = found.folder().join(&copy.file.path);
    let stored = ctx.store.objects().put(&source).await?;
    if stored.key != copy.file.object.key {
        bail!("`{}` changed while it was copied", copy.file.path);
    }

    let destination = project.directory().join(&copy.to);
    ctx.store.objects().copy(&stored.key, &destination).await?;
    if copy.file.executable {
        make_executable(&destination).await?;
    }

    Ok(())
}

fn edited_manifest(project: &Project, found: &FolderChanges, taken: &[Change]) -> Result<String> {
    let mut pack = KdlPack::parse(
        project.manifest_path.clone(),
        found.target().to_owned(),
        found.manifest.clone(),
    )
    .into_diagnostic()?;

    let mut rewrites: Vec<(SourceSpan, &PullAction)> = taken
        .iter()
        .filter_map(|change| match &change.action {
            PullAction::SetVersion { entry, .. }
            | PullAction::Replace { entry, .. }
            | PullAction::Remove { entry, .. } => Some((entry.span, &change.action)),
            PullAction::Add(_) | PullAction::CopyToProject { .. } | PullAction::ByHand { .. } => {
                None
            }
        })
        .collect();
    rewrites.sort_by_key(|(span, _)| Reverse(span.offset()));
    let rewrites = rewrites
        .into_iter()
        .map(|(span, action)| Ok((entry_id(&pack, span)?, action)))
        .collect::<Result<Vec<_>>>()?;
    for (id, action) in rewrites {
        match action {
            PullAction::SetVersion { release, .. } => set_version(&mut pack, id, release)?,
            PullAction::Replace { with, .. } => {
                pack.replace_source(&id, &with.source).into_diagnostic()?
            }
            PullAction::Remove { .. } => {
                pack.apply(&Edit::Remove { id }).into_diagnostic()?;
            }
            PullAction::Add(_) | PullAction::CopyToProject { .. } | PullAction::ByHand { .. } => {}
        }
    }

    for new in taken.iter().flat_map(|change| change.action.added_uses()) {
        add_use(&mut pack, found.target(), found.target_side, &new)?;
    }

    Ok(pack.text().to_owned())
}

fn record_after(found: &FolderChanges, taken: &[Change]) -> InstalledTarget {
    let mut files: BTreeMap<RelativePath, Option<ObjectFile>> = BTreeMap::new();
    let record = |files: &mut BTreeMap<_, _>, file: &ObjectFile| {
        files.insert(file.path.clone(), Some(file.clone()));
    };
    let forget_gone = |files: &mut BTreeMap<_, _>, replaced: &[RelativePath]| {
        for path in replaced {
            if !found.folder().join(path).is_file() {
                files.entry(path.clone()).or_insert(None);
            }
        }
    };

    for change in taken {
        match &change.action {
            PullAction::Add(added) => {
                if let Some(file) = added.installed_file() {
                    record(&mut files, file);
                }
            }
            PullAction::SetVersion { file, replaces, .. } => {
                forget_gone(&mut files, replaces);
                record(&mut files, file);
            }
            PullAction::Replace { with, replaces, .. } => {
                forget_gone(&mut files, replaces);
                if let Some(file) = with.installed_file() {
                    record(&mut files, file);
                }
            }
            PullAction::Remove { .. } => {
                files.extend(change.files.iter().map(|path| (path.clone(), None)));
            }
            PullAction::CopyToProject { copies, .. } => {
                for copy in copies {
                    record(&mut files, &copy.file);
                }
            }
            PullAction::ByHand { .. } => {}
        }
    }

    let mut after = found.built.record.clone();
    after.files.retain(|file| !files.contains_key(&file.path));
    after.files.extend(files.into_values().flatten());

    after
}
