use mcman_edit::Release;
use mcman_kdl::{EntryDescription, KdlNamedNode, ValueKind};
use mcman_kdl_lsp::{Document, Place};
use mcman_model::{
    addons::{version_request::VersionRequest, Addon},
    manifest::Manifest,
    value::ModelValue,
};
use mcman_ops::{
    context::AppContext,
    editing::{AddonInfo, AddonVersionInfo, DatedRelease, DescribeAddon, ListedChannel, Support},
};

use crate::{entries::PackEntries, lookups, pack::Surroundings};

pub async fn about(context: &AppContext, document: &Document, place: &Place) -> Option<String> {
    if place.node.name != Addon::NODE_NAME || !is_about_the_addon(place) {
        return None;
    }
    let addon = PackEntries::read(document)?
        .at(place.node.range.start)?
        .addon?;
    let info = addon.info(context).await.ok()?;
    let version = match lookups::modrinth_project(&place.node) {
        Some(project) => Some(newer_releases(context, document, place, &project.text).await),
        None => {
            let held = addon.version_info(context).await.ok().flatten();
            held.map(|held| held_version(&held))
        }
    };

    Some(card(&info, version))
}

fn is_about_the_addon(place: &Place) -> bool {
    match place.entry.values {
        ValueKind::Variant => !place
            .node
            .written
            .iter()
            .any(|written| names_the_addon(written.entry)),
        _ => names_the_addon(place.entry),
    }
}

fn names_the_addon(entry: &EntryDescription) -> bool {
    match entry.values {
        ValueKind::Url | ValueKind::Path(_) => true,
        ValueKind::Domain(_) => matches!(
            entry.values.domain::<ModelValue>(),
            Some(
                ModelValue::AddonProject(_)
                    | ModelValue::AddonVersion(_)
                    | ModelValue::AddonBuild(_)
                    | ModelValue::PlatformVersion(_)
                    | ModelValue::FabricInstallerVersion
            )
        ),
        _ => ["group", "rev"].contains(&entry.name),
    }
}

async fn newer_releases(
    context: &AppContext,
    document: &Document,
    place: &Place,
    project: &str,
) -> String {
    let manifest = Manifest::read_text(&document.text).manifest;
    let surroundings = Surroundings::of(&manifest, place.node.range.start);
    let releases = lookups::releases(context, &surroundings, &place.node, project)
        .await
        .unwrap_or_default();
    let written = lookups::modrinth_version(&place.node).map(|version| version.text.as_str());
    let channel = written.filter(|written| VersionRequest::of(Some(written)).exact().is_none());
    let latest = lookups::release_fitting(context, &surroundings, &place.node, project, channel)
        .await
        .ok()
        .flatten();
    let entries = PackEntries::look_up(context, document).await;
    let update = entries.as_ref().and_then(|entries| {
        let entry = entries.at(place.node.range.start)?;

        entries.update_for(&entry)
    });

    version_line(&releases, written, latest.as_ref(), update)
}

fn card(info: &AddonInfo, version: Option<String>) -> String {
    let icon = info
        .icon
        .as_ref()
        .map(|url| format!("![]({url}|width=64,height=64)"));
    let title = format!("**{}**", info.title);
    let summary = info.summary.clone();
    let sides = (info.client.is_some() || info.server.is_some()).then(|| {
        format!(
            "client: {} · server: {}",
            side(info.client),
            side(info.server)
        )
    });
    let page = info.page.as_ref().map(|url| {
        let shown = url.as_str().trim_start_matches("https://");

        format!("[{shown}]({url})")
    });

    [icon, Some(title), summary, version, sides, page]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn held_version(held: &AddonVersionInfo) -> String {
    let name = match &held.page {
        Some(page) => format!("[`{}`]({page})", held.name),
        None => format!("`{}`", held.name),
    };
    let channel = held.channel.as_ref();
    let channel = channel
        .filter(|channel| **channel != ListedChannel::Release)
        .map(ToString::to_string);
    let date = held
        .published
        .as_deref()
        .map(|published| published.split('T').next().unwrap_or(published));
    let about: Vec<&str> = channel.as_deref().into_iter().chain(date).collect();

    match about.is_empty() {
        true => format!("on {name}"),
        false => format!("on {name} ({})", about.join(", ")),
    }
}

fn version_line(
    releases: &[DatedRelease],
    pinned: Option<&str>,
    latest: Option<&DatedRelease>,
    update: Option<&Release>,
) -> String {
    let is_pinned =
        |found: &&DatedRelease| pinned.is_some_and(|pinned| found.release.is_written_as(pinned));
    let named =
        |found: &DatedRelease| format!("`{}` ({})", found.release.version_number, found.date);

    match (releases.iter().find(is_pinned), update) {
        (Some(held), Some(update)) => {
            let newer = releases
                .iter()
                .find(|found| found.release == *update)
                .map_or_else(|| format!("`{}`", update.version_number), named);

            format!("on {} · newer: {newer}", named(held))
        }
        (Some(held), None) => format!("on {}, up to date", named(held)),
        (None, _) => match latest {
            Some(latest) => format!("latest that fits: {}", named(latest)),
            None if releases.is_empty() => "no version fits this pack".to_owned(),
            None => "only early versions fit this pack".to_owned(),
        },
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
