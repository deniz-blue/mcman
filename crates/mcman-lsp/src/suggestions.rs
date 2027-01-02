use mcman_edit::{entry_name, PackHeader};
use mcman_editing::{
    find::{self, open, FindRequest, GitHubListing, NextStep, SearchResult},
    platform_versions,
    project_page::{self, PageRequest, KINDS_WITH_A_PROJECT_PAGE},
    providers::PublishedRelease,
};
use mcman_kdl_lsp::{CompletionSite, Document, Suggestion, SuggestionKind};
use mcman_model::{
    addons::{github::GitHubAddon, spigot::SpigotAddon, AddonKind, AddonSource},
    manifest::Manifest,
    platform::PlatformKind,
    project_kind::ProjectKind,
    value::ModelValue,
};
use mcman_resolve::context::AppContext;

use crate::{lookups, pack::Surroundings};

pub async fn for_place(
    context: &AppContext,
    document: &Document,
    place: &CompletionSite,
) -> Vec<Suggestion> {
    let Some(value) = place.entry.values.domain::<ModelValue>().copied() else {
        return Vec::new();
    };
    let manifest = Manifest::read_text(&document.text).manifest;
    let surroundings = Surroundings::of(&manifest, place.node.range.start);
    let found = match value {
        ModelValue::AddonProject(kind) => {
            projects(context, document, place, &surroundings, kind).await
        }
        ModelValue::AddonVersion(AddonKind::Modrinth) => {
            versions(context, place, &surroundings).await
        }
        ModelValue::AddonVersion(AddonKind::Spigot) => spigot_versions(context, place).await,
        ModelValue::AddonVersion(AddonKind::GitHub) => github_tags(context, place).await,
        ModelValue::AddonFile(AddonKind::GitHub) => github_files(context, place).await,
        ModelValue::PlatformVersion(platform) => {
            versions_of_platform(context, platform, surroundings.minecraft()).await
        }
        _ => Vec::new(),
    };
    let listed = value.suggestions().iter().map(|choice| Suggestion {
        label: choice.name.to_owned(),
        value: choice.name.to_owned(),
        description: Some(choice.meaning.to_owned()),
        ..Suggestion::default()
    });

    listed.chain(found).collect()
}

async fn projects(
    context: &AppContext,
    document: &Document,
    place: &CompletionSite,
    surroundings: &Surroundings,
    kind: AddonKind,
) -> Vec<Suggestion> {
    if !KINDS_WITH_A_PROJECT_PAGE.contains(&kind) {
        return Vec::new();
    }
    let header = PackHeader {
        platforms: surroundings.platforms.clone(),
        loaders: surroundings.platform_loaders(),
        ..PackHeader::default()
    };
    let root = document
        .path
        .as_deref()
        .and_then(|path| path.parent())
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let request = FindRequest {
        header,
        kind: Some(surroundings.project_kind()),
        source: kind,
        text: place.typed.clone(),
        root,
    };

    match find::search(context, &request).await {
        Ok(found) => found
            .into_iter()
            .filter_map(|found| project(found, &place.typed))
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn project(found: SearchResult, typed: &str) -> Option<Suggestion> {
    let value = match &found.next_step {
        NextStep::Add(addon) => entry_name(addon),
        NextStep::Open(GitHubListing::Releases(addon)) => addon.repository.to_string(),
        NextStep::Open(GitHubListing::Assets { .. }) | NextStep::Download(_) => return None,
        NextStep::Type(text) => text.clone(),
    };
    let detail = match found.project.downloads {
        Some(downloads) => format!("{value} · {} downloads", abbreviated_count(downloads)),
        None => value.clone(),
    };

    Some(Suggestion {
        label: found.project.title,
        matches: Some(typed.to_owned()),
        kind: SuggestionKind::Project,
        detail: Some(detail),
        description: (!found.note.is_empty()).then_some(found.note),
        documentation: Some(found.project.summary),
        snippet:
            matches!(&found.next_step, NextStep::Add(addon) if addon.kind() == AddonKind::Spigot)
                .then(|| value.clone()),
        value,
    })
}

fn abbreviated_count(count: u64) -> String {
    match count {
        1_000_000.. => format!("{:.1}M", count as f64 / 1_000_000.0),
        1_000.. => format!("{:.1}k", count as f64 / 1_000.0),
        _ => count.to_string(),
    }
}

async fn versions(
    context: &AppContext,
    place: &CompletionSite,
    surroundings: &Surroundings,
) -> Vec<Suggestion> {
    let Some(project) = lookups::modrinth_project(&place.node) else {
        return Vec::new();
    };
    let Ok(releases) = lookups::releases(context, surroundings, &place.node, &project.text).await
    else {
        return Vec::new();
    };
    releases.into_iter().map(release_by_id).collect()
}

async fn spigot_versions(context: &AppContext, place: &CompletionSite) -> Vec<Suggestion> {
    let written = lookups::written_as(&place.node, ModelValue::AddonProject(AddonKind::Spigot));
    let Some(resource) = written else {
        return Vec::new();
    };
    let request = PageRequest {
        source: AddonSource::Spigot(SpigotAddon {
            resource: resource.text.clone(),
            version: None,
        }),
        kind: ProjectKind::Plugin,
        written_loader: None,
        loaders: Vec::new(),
        minecraft: None,
    };
    let Ok(page) = project_page::load(context, &request).await else {
        return Vec::new();
    };

    page.releases.into_iter().map(release_by_id).collect()
}

fn release_by_id(found: PublishedRelease) -> Suggestion {
    let date = found.date.unwrap_or_default();
    let channel = found.channel.as_ref().map(ToString::to_string);
    let file = found.version.file;
    let name = file.map(|file| file.path.to_string()).unwrap_or_default();

    Suggestion {
        label: found.version.number.clone(),
        value: found.version.id,
        kind: SuggestionKind::Version,
        detail: Some(format!("{date} · {}", channel.unwrap_or_default())),
        documentation: Some(name),
        ..Suggestion::default()
    }
}

async fn github_releases(context: &AppContext, place: &CompletionSite) -> Vec<SearchResult> {
    let repository = lookups::written_as(&place.node, ModelValue::AddonProject(AddonKind::GitHub));
    let Some(repository) = repository else {
        return Vec::new();
    };
    let Ok(repository) = repository.text.parse() else {
        return Vec::new();
    };
    let listing = GitHubListing::Releases(GitHubAddon::latest_of(repository));

    open(context, &listing).await.unwrap_or_default()
}

async fn github_tags(context: &AppContext, place: &CompletionSite) -> Vec<Suggestion> {
    github_releases(context, place)
        .await
        .into_iter()
        .map(|found| Suggestion {
            detail: Some(found.note),
            ..version_named(found.project.title)
        })
        .collect()
}

async fn github_files(context: &AppContext, place: &CompletionSite) -> Vec<Suggestion> {
    let written = lookups::written_as(&place.node, ModelValue::AddonVersion(AddonKind::GitHub));
    let wanted = github_releases(context, place)
        .await
        .into_iter()
        .filter_map(|found| match found.next_step {
            NextStep::Open(listing) => Some(listing),
            _ => None,
        })
        .find(|listing| match (listing, written) {
            (GitHubListing::Assets { release, .. }, Some(written)) => {
                release.tag.as_deref() == Some(written.text.as_str())
            }
            (GitHubListing::Assets { is_latest, .. }, None) => *is_latest,
            _ => false,
        });
    let Some(listing) = wanted else {
        return Vec::new();
    };

    open(context, &listing)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|found| match found.next_step {
            NextStep::Add(AddonSource::GitHub(github)) => Some(Suggestion {
                label: found.project.title,
                value: github.asset?,
                kind: SuggestionKind::File,
                ..Suggestion::default()
            }),
            _ => None,
        })
        .collect()
}

async fn versions_of_platform(
    context: &AppContext,
    platform: PlatformKind,
    minecraft: Option<&str>,
) -> Vec<Suggestion> {
    let Ok(versions) = platform_versions::list(context, platform, minecraft).await else {
        return Vec::new();
    };

    versions
        .into_iter()
        .map(|found| Suggestion {
            detail: (!found.note.is_empty()).then(|| found.note.to_owned()),
            ..version_named(found.version)
        })
        .collect()
}

fn version_named(version: String) -> Suggestion {
    Suggestion {
        label: version.clone(),
        value: version,
        kind: SuggestionKind::Version,
        ..Suggestion::default()
    }
}
