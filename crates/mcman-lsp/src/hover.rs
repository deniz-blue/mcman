use kdl_language_server::{Document, Place};
use mcman_edit::Release;
use mcman_model::{addons::AddonKind, manifest::Manifest, value::ModelValue};
use mcman_ops::{
    context::AppContext,
    editing::{project_summary, DatedRelease, ProjectSummary, SourceKind, Support},
};

use crate::{entries::PackEntries, lookups, pack::Surroundings};

pub async fn about(context: &AppContext, document: &Document, place: &Place) -> Option<String> {
    let value = place.entry.values.domain::<ModelValue>().copied()?;
    let is_modrinth = matches!(
        value,
        ModelValue::AddonProject(AddonKind::Modrinth)
            | ModelValue::AddonVersion(AddonKind::Modrinth)
    );

    if !is_modrinth {
        return None;
    }

    let project = lookups::modrinth_project(&place.node)?;
    let manifest = Manifest::read_text(&document.text).manifest;
    let surroundings = Surroundings::of(&manifest, place.node.range.start);
    let summary = project_summary(context, SourceKind::Modrinth, &project.text)
        .await
        .ok()?;
    let releases = lookups::releases(context, &surroundings, &place.node, &project.text)
        .await
        .unwrap_or_default();
    let pinned = lookups::modrinth_version(&place.node).map(|version| version.text.as_str());
    let entries = PackEntries::look_up(context, document).await;
    let update = entries.as_ref().and_then(|entries| {
        let entry = entries.at(place.node.range.start)?;

        entries.update_for(&entry)
    });

    Some(card(&summary, &releases, pinned, update))
}

fn card(
    project: &ProjectSummary,
    releases: &[DatedRelease],
    pinned: Option<&str>,
    update: Option<&Release>,
) -> String {
    let icon = project
        .icon
        .as_deref()
        .map(|url| format!("![]({url}|width=64,height=64)\n\n"))
        .unwrap_or_default();

    format!(
        "{icon}**{title}**\n\n{summary}\n\n{version}\n\nclient: {client} · server: {server}\n\n\
         [{shown}]({url})",
        title = project.title,
        summary = project.summary,
        version = version_line(releases, pinned, update),
        client = side(project.client),
        server = side(project.server),
        shown = project.url.trim_start_matches("https://"),
        url = project.url,
    )
}

fn version_line(
    releases: &[DatedRelease],
    pinned: Option<&str>,
    update: Option<&Release>,
) -> String {
    let is_pinned = |found: &&DatedRelease| {
        pinned.is_some_and(|pinned| {
            found.release.version_id == pinned || found.release.version_number == pinned
        })
    };
    let named =
        |found: &DatedRelease| format!("`{}` ({})", found.release.version_number, found.date);
    let newest = releases
        .iter()
        .find(|found| found.channel == "release")
        .or_else(|| releases.first());

    match (releases.iter().find(is_pinned), update) {
        (Some(held), Some(update)) => {
            let newer = releases
                .iter()
                .find(|found| found.release == *update)
                .map_or_else(|| format!("`{}`", update.version_number), named);

            format!("on {} · newer: {newer}", named(held))
        }
        (Some(held), None) => format!("on {}, up to date", named(held)),
        (None, _) => newest.map_or_else(
            || "no version fits this pack".to_owned(),
            |newest| format!("newest that fits: {}", named(newest)),
        ),
    }
}

fn side(support: Option<Support>) -> &'static str {
    match support {
        Some(Support::Required) => "required",
        Some(Support::Optional) => "optional",
        Some(Support::Unsupported) => "unsupported",
        None => "unknown",
    }
}
