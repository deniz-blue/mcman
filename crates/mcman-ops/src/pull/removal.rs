use mcman_io::relative_path::RelativePath;
use miette::Result;

use crate::{
    context::AppContext,
    pull::{
        cache::ChangeCache,
        change::{Action, ByHandReason, Change, Event},
        compare::ComparedFolder,
        folder::addon_folder,
        next_build::NextBuild,
        renamed::DeletedFile,
        target_in_project::TargetInProject,
    },
    resolve::declared::{DeclaredEntry, DeclaredSource},
};

pub async fn removals(
    ctx: &AppContext,
    cache: &ChangeCache,
    target: &TargetInProject<'_>,
    folder: &ComparedFolder<'_>,
    mut deleted: Vec<DeletedFile>,
) -> Result<Vec<Change>> {
    let next = &folder.next_build;
    deleted.sort_by_key(|file| {
        next.entry_of(&file.in_next_build)
            .map(|entry| entry.written.span)
    });
    let mut changes = Vec::new();

    let same_entry = |first: &DeletedFile, second: &DeletedFile| {
        next.is_same_entry(&first.in_next_build, &second.in_next_build)
    };
    for files in deleted.chunk_by(same_entry) {
        let by_hand = |file: &DeletedFile, reason| {
            Change::by_hand(&file.path, file.event(&folder.root), reason)
        };
        let Some(entry) = next.entry_of(&files[0].in_next_build) else {
            let reason = ByHandReason::RemoveWhereItComesFrom;
            changes.extend(files.iter().map(|file| by_hand(file, reason.clone())));
            continue;
        };
        let is_the_whole_line = files.len()
            == next.files_of_same_entry(&files[0].in_next_build).count()
            && matches!(entry.source, DeclaredSource::Use(_))
            && !entry.is_a_folder();
        if !is_the_whole_line {
            changes.extend(
                files
                    .iter()
                    .map(|file| by_hand(file, entry.how_to_remove(&file.in_next_build))),
            );
            continue;
        }
        let mut change = target.line_removal(folder, entry, files);
        if let Some(name) = mod_name(ctx, cache, next, &files[0]).await? {
            change.display_name = name;
        }
        changes.push(change);
    }

    Ok(changes)
}

async fn mod_name(
    ctx: &AppContext,
    cache: &ChangeCache,
    next_build: &NextBuild<'_>,
    file: &DeletedFile,
) -> Result<Option<String>> {
    if addon_folder(&file.path).is_none() {
        return Ok(None);
    }
    let key = &next_build.files[&file.in_next_build].content.key;

    Ok(cache.installed_jar(ctx, key).await?.declared_name)
}

impl TargetInProject<'_> {
    fn line_removal(
        &self,
        folder: &ComparedFolder<'_>,
        entry: &DeclaredEntry<'_>,
        files: &[DeletedFile],
    ) -> Change {
        let is_conflict = folder.changed_since_last_build(files.iter().map(|file| &file.path));
        let also_reaches = self.others_declaring(entry.written.span);
        let is_used_by_another_non_pack_target = self.is_used_by_a_non_pack_target(&also_reaches);
        let all_disabled = files
            .iter()
            .all(|file| file.event(&folder.root) == Event::Disabled);
        let event = if all_disabled {
            Event::Disabled
        } else {
            Event::Removed
        };
        let action = Action::Remove {
            entry: entry.written.clone(),
            is_used_by_another_non_pack_target,
        };

        Change {
            display_name: entry.written.name.clone(),
            files: files.iter().map(|file| file.path.clone()).collect(),
            is_conflict,
            also_reaches,
            is_picked_by_default: !is_conflict && !is_used_by_another_non_pack_target,
            ..Change::new(&files[0].path, event, action)
        }
    }
}

impl DeclaredEntry<'_> {
    fn how_to_remove(&self, installed: &RelativePath) -> ByHandReason {
        let entry = self.written.name.clone();

        match self.source {
            DeclaredSource::Use(_) => {
                match self
                    .project_path_of(installed)
                    .filter(|_| self.is_a_folder())
                {
                    Some(file) => ByHandReason::DeleteInProject { file },
                    None => ByHandReason::LineInstallsOtherFiles { entry },
                }
            }
            DeclaredSource::Include => ByHandReason::RemoveFromInclude { entry },
            DeclaredSource::Package => ByHandReason::MadeByPackage { package: entry },
        }
    }
}
