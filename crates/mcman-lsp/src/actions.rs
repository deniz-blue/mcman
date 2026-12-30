use std::ops::Range;

use mcman_edit::{Edit, Entry, InsertionPoint, PackDocument};
use mcman_editing::{additions::plan_modrinth, releases::release_taken};
use mcman_kdl_lsp::{Document, QuickFix};
use mcman_model::addons::{modrinth::ModrinthAddon, version_request::VersionRequest, AddonSource};
use mcman_model::project_kind::ProjectKind;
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
        actions.extend(update(&entries, &entry));
        actions.extend(pin(context, &entries, &entry).await);
        actions.extend(unpin(&entries, &entry));
        actions.extend(add_needed(context, &entries, &entry).await);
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
    let title = format!("Update {} to {}", entry.name, release.version_number);
    let edit = Edit::SetVersion {
        id: entry.id.clone(),
        release,
    };

    action(entries, title, vec![edit])
}

fn update_all(entries: &PackEntries) -> Option<QuickFix> {
    let edits: Vec<Edit> = entries
        .all()
        .into_iter()
        .filter_map(|entry| {
            Some(Edit::SetVersion {
                id: entry.id.clone(),
                release: entries.update_for(entry)?.clone(),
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
    let modrinth = entry.modrinth.as_ref().filter(|_| !entry.pinned)?;
    let header = entries.header();
    let loaders = match &modrinth.loader {
        Some(loader) => vec![loader.clone()],
        None => ProjectKind::loaders_for_folder(&entry.folder, &header.loaders),
    };
    let locked = modrinth.version_id.as_deref();
    let request = locked.map_or_else(|| entry.version_request(), VersionRequest::Exact);
    let found = release_taken(
        context,
        &modrinth.project,
        loaders,
        header.minecraft.as_deref(),
        request,
    )
    .await
    .ok()??;
    let title = format!("Pin {} to {}", entry.name, found.release.version_number);
    let edit = Edit::Pin {
        id: entry.id.clone(),
        release: found.release,
    };

    action(entries, title, vec![edit])
}

fn unpin(entries: &PackEntries, entry: &Entry) -> Option<QuickFix> {
    if !entry.pinned {
        return None;
    }
    let edit = Edit::ClearVersion {
        id: entry.id.clone(),
    };

    action(entries, format!("Unpin {}", entry.name), vec![edit])
}

async fn add_needed(
    context: &AppContext,
    entries: &PackEntries,
    entry: &Entry,
) -> Option<QuickFix> {
    let modrinth = entry.modrinth.as_ref()?;
    let info = entries.info(entry)?;
    let header = entries.header();
    let place = InsertionPoint::After(entry.id.clone());
    let is_itself = |name: &String| *name == modrinth.project || *name == info.project_id;
    let mut present = entries.pack().projects_present(&place);
    present.retain(
        |there| !matches!(&there.source, AddonSource::Modrinth(there) if is_itself(&there.id)),
    );
    let kind = ProjectKind::in_folder(&entry.folder, &header.loaders);
    let addon = ModrinthAddon {
        id: modrinth.project.clone(),
        version: entry.version.clone().filter(|_| entry.pinned),
        channel: None,
        loader: None,
        files: Vec::new(),
    };
    let needed: Vec<_> = plan_modrinth(context, &header, kind, &addon, &present)
        .await
        .ok()?
        .into_iter()
        .flatten()
        .filter(|addon| addon.name != info.slug)
        .collect();

    if needed.is_empty() {
        return None;
    }
    let titles: Vec<&str> = needed.iter().map(|addon| addon.title.as_str()).collect();
    let title = format!("Add what {} needs: {}", entry.name, titles.join(", "));
    let edits = needed
        .into_iter()
        .rev()
        .map(|addon| Edit::Add {
            place: place.clone(),
            addon: Box::new(addon),
        })
        .collect();

    action(entries, title, edits)
}
