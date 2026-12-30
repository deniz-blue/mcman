use std::ops::Range;

use mcman_edit::{Edit, Entry, PackDocument, Place};
use mcman_kdl_lsp::{Action, Document};
use mcman_model::addons::{modrinth::ModrinthAddon, version_request::VersionRequest, AddonSource};
use mcman_model::project_kind::ProjectKind;
use mcman_ops::{
    context::AppContext,
    editing::{
        additions::{plan_addition, AdditionRequest, NamesBySide},
        candidate::Candidate,
        releases::release_taken,
    },
};
use mcman_types::Side;

use crate::entries::PackEntries;

pub async fn for_selection(
    context: &AppContext,
    document: &Document,
    selected: Range<usize>,
) -> Vec<Action> {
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

fn action(entries: &PackEntries, title: String, edits: Vec<Edit>) -> Option<Action> {
    Some(Action {
        new_text: entries.edited(edits)?,
        title,
    })
}

fn update(entries: &PackEntries, entry: &Entry) -> Option<Action> {
    let release = entries.update_for(entry)?.clone();
    let title = format!("Update {} to {}", entry.name, release.version_number);
    let edit = Edit::SetVersion {
        id: entry.id.clone(),
        release,
    };

    action(entries, title, vec![edit])
}

fn update_all(entries: &PackEntries) -> Option<Action> {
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

async fn pin(context: &AppContext, entries: &PackEntries, entry: &Entry) -> Option<Action> {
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

fn unpin(entries: &PackEntries, entry: &Entry) -> Option<Action> {
    if !entry.pinned {
        return None;
    }
    let edit = Edit::ClearVersion {
        id: entry.id.clone(),
    };

    action(entries, format!("Unpin {}", entry.name), vec![edit])
}

async fn add_needed(context: &AppContext, entries: &PackEntries, entry: &Entry) -> Option<Action> {
    let modrinth = entry.modrinth.as_ref()?;
    let info = entries.info(entry)?;
    let header = entries.header();
    let place = Place::After(entry.id.clone());
    let is_itself = |name: &String| *name == modrinth.project || *name == info.project_id;
    let present = |side| {
        let mut names = entries.pack().projects_present(&place, side);
        names.retain(|name| !is_itself(name));

        names
    };
    let request = AdditionRequest {
        kind: ProjectKind::in_folder(&entry.folder, &header.loaders),
        candidate: Candidate {
            slug: Some(info.slug.clone()),
            ..Candidate::from(AddonSource::Modrinth(ModrinthAddon {
                id: modrinth.project.clone(),
                version: entry.version.clone().filter(|_| entry.pinned),
                channel: None,
                loader: None,
                files: Vec::new(),
            }))
        },
        present: NamesBySide {
            client: present(Side::Client),
            server: present(Side::Server),
            both: present(Side::Both),
        },
        manifest: entries.manifest.clone(),
        header,
        listed_checksums: &[],
    };
    let needed: Vec<_> = plan_addition(context, &request)
        .await
        .ok()?
        .addons
        .into_iter()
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
