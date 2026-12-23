use kdl_language_server::{Document, Place, Suggestion, SuggestionKind};
use mcman_api::{fabric::FabricMetaClient, mojang::MojangClient, mojang::MojangVersionType};
use mcman_edit::PackHeader;
use mcman_model::{
    addons::AddonKind, manifest::Manifest, platform::PlatformKind, value::ModelValue,
};
use mcman_ops::{
    context::AppContext,
    editing::{find, open, Candidate, Drill, FindRequest, Found, SourceKind, Then},
};

use crate::{lookups, pack::Surroundings};

pub async fn for_place(
    context: &AppContext,
    document: &Document,
    place: &Place,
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
        ModelValue::AddonVersion(AddonKind::GitHub) => github_tags(context, place).await,
        ModelValue::AddonFile(AddonKind::GitHub) => github_files(context, place).await,
        ModelValue::PlatformVersion(PlatformKind::Minecraft) => minecraft_versions(context).await,
        ModelValue::PlatformVersion(PlatformKind::Fabric) => fabric_loaders(context).await,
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

fn source_of(kind: AddonKind) -> Option<SourceKind> {
    match kind {
        AddonKind::Modrinth => Some(SourceKind::Modrinth),
        AddonKind::CurseForge => Some(SourceKind::CurseForge),
        AddonKind::Hangar => Some(SourceKind::Hangar),
        AddonKind::GitHub => Some(SourceKind::GitHub),
        _ => None,
    }
}

async fn projects(
    context: &AppContext,
    document: &Document,
    place: &Place,
    surroundings: &Surroundings,
    kind: AddonKind,
) -> Vec<Suggestion> {
    let Some(source) = source_of(kind) else {
        return Vec::new();
    };
    let header = PackHeader {
        minecraft: surroundings.minecraft().map(str::to_owned),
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
        source,
        text: place.typed.clone(),
        root,
    };

    match find(context, &request).await {
        Ok(found) => found
            .into_iter()
            .filter_map(|found| project(found, &place.typed))
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn project(found: Found, typed: &str) -> Option<Suggestion> {
    let value = match &found.then {
        Then::Add(candidate) => candidate.entry_name(),
        Then::Open(Drill::Releases { repository }) => repository.clone(),
        Then::Open(Drill::Assets { .. }) | Then::Download(_) => return None,
        Then::Type(text) => text.clone(),
    };
    let detail = match found.downloads {
        Some(downloads) => format!("{value} · {} downloads", shortened(downloads)),
        None => value.clone(),
    };

    Some(Suggestion {
        label: found.title,
        matches: Some(typed.to_owned()),
        kind: SuggestionKind::Project,
        detail: Some(detail),
        description: (!found.note.is_empty()).then_some(found.note),
        documentation: Some(found.description),
        value,
        snippet: None,
    })
}

fn shortened(count: u64) -> String {
    match count {
        1_000_000.. => format!("{:.1}M", count as f64 / 1_000_000.0),
        1_000.. => format!("{:.1}k", count as f64 / 1_000.0),
        _ => count.to_string(),
    }
}

async fn versions(
    context: &AppContext,
    place: &Place,
    surroundings: &Surroundings,
) -> Vec<Suggestion> {
    let Some(project) = lookups::modrinth_project(&place.node) else {
        return Vec::new();
    };
    let Ok(releases) = lookups::releases(context, surroundings, &place.node, &project.text).await
    else {
        return Vec::new();
    };
    releases
        .into_iter()
        .map(|found| Suggestion {
            label: found.release.version_number.clone(),
            value: found.release.version_id,
            kind: SuggestionKind::Version,
            detail: Some(format!("{} · {}", found.date, found.channel)),
            documentation: Some(found.release.file_name),
            ..Suggestion::default()
        })
        .collect()
}

async fn github_releases(context: &AppContext, place: &Place) -> Vec<Found> {
    let repository = lookups::written_as(&place.node, ModelValue::AddonProject(AddonKind::GitHub));
    let Some(repository) = repository else {
        return Vec::new();
    };
    let drill = Drill::Releases {
        repository: repository.text.clone(),
    };

    open(context, &drill).await.unwrap_or_default()
}

async fn github_tags(context: &AppContext, place: &Place) -> Vec<Suggestion> {
    github_releases(context, place)
        .await
        .into_iter()
        .map(|found| Suggestion {
            detail: Some(found.note),
            ..version_named(found.title)
        })
        .collect()
}

async fn github_files(context: &AppContext, place: &Place) -> Vec<Suggestion> {
    let written = lookups::written_as(&place.node, ModelValue::AddonVersion(AddonKind::GitHub));
    let wanted = github_releases(context, place)
        .await
        .into_iter()
        .filter_map(|found| match found.then {
            Then::Open(drill) => Some(drill),
            _ => None,
        })
        .find(|drill| match (drill, written) {
            (Drill::Assets { tag, .. }, Some(written)) => *tag == written.text,
            (Drill::Assets { is_latest, .. }, None) => *is_latest,
            _ => false,
        });
    let Some(drill) = wanted else {
        return Vec::new();
    };

    open(context, &drill)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|found| match found.then {
            Then::Add(Candidate::GitHub { asset, .. }) => Some(Suggestion {
                label: found.title,
                value: asset?,
                kind: SuggestionKind::File,
                ..Suggestion::default()
            }),
            _ => None,
        })
        .collect()
}

async fn minecraft_versions(context: &AppContext) -> Vec<Suggestion> {
    let client = MojangClient::new(context.cached_http.clone());
    let Ok(manifest) = client.version_manifest().await else {
        return Vec::new();
    };

    manifest
        .versions
        .into_iter()
        .filter(|version| version.kind == MojangVersionType::Release)
        .map(|version| version_named(version.id))
        .collect()
}

async fn fabric_loaders(context: &AppContext) -> Vec<Suggestion> {
    let client = FabricMetaClient::new(context.cached_http.clone());
    let Ok(loaders) = client.loader_versions().await else {
        return Vec::new();
    };

    loaders
        .into_iter()
        .map(|loader| Suggestion {
            detail: loader.stable.then(|| "stable".to_owned()),
            ..version_named(loader.version)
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
