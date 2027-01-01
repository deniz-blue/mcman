use mcman_api::modrinth::{ModrinthProject, ModrinthProjectId};
use mcman_editing::providers::{
    modrinth::{release_taken, releases_of},
    PublishedRelease,
};
use mcman_kdl_lsp::{NodeAt, Written};
use mcman_model::{
    addons::{version_request::VersionRequest, AddonKind},
    value::ModelValue,
};
use mcman_resolve::context::AppContext;
use miette::{IntoDiagnostic, Result};

use crate::pack::Surroundings;

pub fn value_of(written: &Written) -> Option<ModelValue> {
    written.entry.values.domain::<ModelValue>().copied()
}

pub fn written_as(node: &NodeAt, wanted: ModelValue) -> Option<&Written> {
    node.written
        .iter()
        .find(|written| value_of(written) == Some(wanted))
}

pub fn modrinth_project(node: &NodeAt) -> Option<&Written> {
    written_as(node, ModelValue::AddonProject(AddonKind::Modrinth))
        .filter(|project| !project.text.is_empty())
}

pub fn modrinth_version(node: &NodeAt) -> Option<&Written> {
    written_as(node, ModelValue::AddonVersion(AddonKind::Modrinth))
        .filter(|version| !version.text.is_empty())
}

pub fn modrinth_loader(node: &NodeAt) -> Option<&str> {
    written_as(node, ModelValue::ModLoader).map(|loader| loader.text.as_str())
}

pub async fn releases(
    context: &AppContext,
    surroundings: &Surroundings,
    node: &NodeAt,
    project: &str,
) -> Result<Vec<PublishedRelease>> {
    let chosen = modrinth_loader(node);

    releases_of(
        context,
        project,
        chosen,
        surroundings.platform_loaders(),
        surroundings.minecraft(),
    )
    .await
}

pub async fn release_fitting(
    context: &AppContext,
    surroundings: &Surroundings,
    node: &NodeAt,
    project: &str,
) -> Result<Option<PublishedRelease>> {
    let chosen = modrinth_loader(node);
    let channel = node
        .find_written(|entry| entry.name == "channel")
        .and_then(|channel| channel.text.parse().ok())
        .unwrap_or_default();

    release_taken(
        context,
        project,
        chosen,
        surroundings.platform_loaders(),
        surroundings.minecraft(),
        VersionRequest::Latest(channel),
    )
    .await
}

pub async fn project(context: &AppContext, project: &str) -> Result<Option<ModrinthProject>> {
    let client = context.modrinth();

    context
        .modrinth_projects
        .project(&client, &ModrinthProjectId(project.to_owned()))
        .await
        .into_diagnostic()
}
