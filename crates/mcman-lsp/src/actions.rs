use std::ops::Range;

use mcman_edit::{addon_name, Edit, Entry, EntryId, InsertionPoint, PackDocument, VersionChange};
use mcman_editing::{additions::plan_addition, providers::modrinth::release_taken};
use mcman_kdl_lsp::{Document, QuickFix};
use mcman_model::addons::{modrinth::ModrinthAddon, version_request::VersionRequest, AddonSource};
use mcman_model::project_kind::ProjectKind;
use mcman_model::version::exact_version;
use mcman_resolve::context::AppContext;

use crate::entries::PackEntries;

pub async fn for_selection(
    context: &AppContext,
    document: &Document,
    selected: Range<usize>,
) -> Vec<QuickFix> {
    let Some(entries) = PackEntries::look_up(context, document).await else {
        return Vec::new();
    };
    let mut actions = Vec::new();

    if let Some(entry) = entries.at(selected.start) {
        actions.extend(update(&entries, entry));
        actions.extend(pin(context, &entries, entry).await);
        actions.extend(unpin(&entries, entry));
        actions.extend(add_needed(context, &entries, entry).await);
    }
    actions.extend(update_all(&entries));

    actions
}

fn action(entries: &PackEntries, title: String, edits: Vec<Edit>) -> Option<QuickFix> {
    Some(QuickFix {
        new_text: entries.edited(edits)?,
        title,
    })
}

fn update(entries: &PackEntries, entry: &Entry) -> Option<QuickFix> {
    let release = entries.update_for(entry)?.clone();
    let title = format!("Update {} to {}", entry.name, release.number);
    let edit = Edit::ChangeVersion {
        id: entry.id.clone(),
        change: VersionChange::Update(Box::new(release)),
    };

    action(entries, title, vec![edit])
}

fn update_all(entries: &PackEntries) -> Option<QuickFix> {
    let edits: Vec<Edit> = entries
        .all()
        .into_iter()
        .filter_map(|entry| {
            Some(Edit::ChangeVersion {
                id: entry.id.clone(),
                change: VersionChange::Update(Box::new(entries.update_for(entry)?.clone())),
            })
        })
        .collect();

    if edits.len() < 2 {
        return None;
    }

    action(
        entries,
        format!("Update all {} entries", edits.len()),
        edits,
    )
}

async fn pin(context: &AppContext, entries: &PackEntries, entry: &Entry) -> Option<QuickFix> {
    let modrinth = entry.modrinth().filter(|_| !entry.is_pinned())?;
    let header = entries.header();
    let locked = exact_version(modrinth.version.as_deref());
    let request = locked.map_or_else(|| entry.version_request(), VersionRequest::Exact);
    let found = release_taken(
        context,
        &modrinth.id,
        modrinth.loader.as_deref(),
        header.loaders.clone(),
        header.minecraft(),
        request,
    )
    .await
    .ok()??;
    let title = format!("Pin {} to {}", entry.name, found.version.number);
    let edit = Edit::ChangeVersion {
        id: entry.id.clone(),
        change: VersionChange::Pin(Box::new(found.version)),
    };

    action(entries, title, vec![edit])
}

fn unpin(entries: &PackEntries, entry: &Entry) -> Option<QuickFix> {
    if !entry.is_pinned() {
        return None;
    }
    let edit = Edit::ChangeVersion {
        id: entry.id.clone(),
        change: VersionChange::Unpin,
    };

    action(entries, format!("Unpin {}", entry.name), vec![edit])
}

async fn add_needed(
    context: &AppContext,
    entries: &PackEntries,
    entry: &Entry,
) -> Option<QuickFix> {
    let modrinth = entry.modrinth()?;
    let found = entries.versions_of(entry)?;
    let place = InsertionPoint::After(entry.id.clone());
    let mut without = entries.pack().clone();
    without
        .apply(&Edit::Remove {
            id: entry.id.clone(),
        })
        .ok()?;
    let beside = entry
        .id
        .0
        .rsplit_once('/')
        .map_or(InsertionPoint::InFolder(""), |(parent, _)| {
            InsertionPoint::Into(EntryId(parent.to_owned()))
        });
    let wanted = AddonSource::Modrinth(ModrinthAddon::new(
        &modrinth.id,
        entry.version.clone().filter(|_| entry.is_pinned()),
    ));
    let kind = ProjectKind::in_folder(&entry.folder, &entries.header().loaders);
    let needed: Vec<_> = plan_addition(context, &without, &wanted, &beside, kind)
        .await
        .ok()?
        .into_iter()
        .flatten()
        .filter(|planned| planned.addition.addon.source.name() != found.project.slug)
        .collect();

    if needed.is_empty() {
        return None;
    }
    let titles: Vec<String> = needed
        .iter()
        .map(|planned| addon_name(&planned.addition.addon))
        .collect();
    let title = format!("Add what {} needs: {}", entry.name, titles.join(", "));
    let edits = needed
        .into_iter()
        .rev()
        .map(|planned| {
            let folder = planned.install_folder();

            Edit::Add {
                place: if folder == kind.folder() {
                    place.clone()
                } else {
                    InsertionPoint::InFolder(folder)
                },
                addition: Box::new(planned.addition),
            }
        })
        .collect();

    action(entries, title, edits)
}
