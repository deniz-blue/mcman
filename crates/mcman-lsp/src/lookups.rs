use mcman_api::modrinth::{ModrinthProject, ModrinthProjectId};
use mcman_kdl_lsp::{NodeAt, Written};
use mcman_model::{addons::AddonKind, value::ModelValue};
use mcman_ops::{
    context::AppContext,
    editing::{release_taken, releases_of, DatedRelease},
};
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

pub async fn releases(
    context: &AppContext,
    surroundings: &Surroundings,
    node: &NodeAt,
    project: &str,
) -> Result<Vec<DatedRelease>> {
    let chosen = written_as(node, ModelValue::ModLoader).map(|loader| loader.text.as_str());

    releases_of(
        context,
        project,
        surroundings.loaders(chosen),
        surroundings.minecraft(),
    )
    .await
}

pub async fn release_fitting(
    context: &AppContext,
    surroundings: &Surroundings,
    node: &NodeAt,
    project: &str,
    written: Option<&str>,
) -> Result<Option<DatedRelease>> {
    let chosen = written_as(node, ModelValue::ModLoader).map(|loader| loader.text.as_str());

    release_taken(
        context,
        project,
        surroundings.loaders(chosen),
        surroundings.minecraft(),
        written,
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
