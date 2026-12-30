use miette::Result;

use crate::{
    context::AppContext,
    package_cache::object_file::ObjectFile,
    pull::{
        cache::ChangeCache,
        change::Change,
        compare::FolderDifferences,
        copy_change::{edit_change, new_file_changes},
        folder::addon_folder,
        jar_change::ChangedJar,
        removal::removals,
        target_in_project::TargetInProject,
    },
    resolve::declared::DeclaredEntry,
};

impl FolderDifferences<'_> {
    pub async fn into_changes(
        self,
        ctx: &AppContext,
        cache: &ChangeCache,
        target: &TargetInProject<'_>,
    ) -> Result<Vec<Change>> {
        let Self {
            folder,
            deleted,
            edited,
            added,
        } = self;
        let is_addon = |file: &ObjectFile| addon_folder(&file.path).is_some();
        let is_written_as_a_file = |file: &ObjectFile| {
            let entry = folder.next_build.entry_of(&file.path);
            entry.is_some_and(DeclaredEntry::is_a_project_file)
        };
        let (mut jars, edited): (Vec<_>, Vec<_>) = edited
            .into_iter()
            .partition(|file| is_addon(file) && !is_written_as_a_file(file));
        let (added_jars, added): (Vec<_>, Vec<_>) = added.into_iter().partition(is_addon);
        jars.extend(added_jars);
        let jars = ChangedJar::pair(ctx, cache, &folder, jars).await?;
        let deleted = deleted
            .into_iter()
            .filter(|gone| {
                !jars
                    .iter()
                    .any(|jar| jar.replaces_the_entry_of(&folder.next_build, &gone.in_next_build))
            })
            .collect();

        let mut changes = Vec::new();
        for jar in jars {
            changes.push(jar.into_change(cache, target, &folder).await?);
        }
        changes.extend(removals(ctx, cache, target, &folder, deleted).await?);
        for file in edited {
            changes.push(edit_change(ctx, cache, target, &folder, file).await?);
        }
        changes.extend(new_file_changes(cache, target, &folder, added).await?);
        for change in &mut changes {
            let were_there = |file| folder.there_before_first_build.contains(file);
            if change.files.iter().all(were_there) {
                change.is_picked_by_default = false;
            }
        }
        changes.sort_by(|first, second| {
            (!first.is_picked_by_default, first.event, &first.path).cmp(&(
                !second.is_picked_by_default,
                second.event,
                &second.path,
            ))
        });

        Ok(changes)
    }
}
