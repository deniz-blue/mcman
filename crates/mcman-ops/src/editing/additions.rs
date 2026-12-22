use std::collections::HashSet;

use mcman_api::modrinth::{
    ModrinthClient, ModrinthDependencyType, ModrinthProject, ModrinthProjectId, ModrinthSearch,
    ModrinthSearchHit, ModrinthSideSupport, ModrinthVersion, ModrinthVersionType,
};
use mcman_edit::{NewAddon, PackHeader};
use mcman_types::Side;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    editing::{
        project_kind::ProjectKind,
        releases::{compatible_versions, release_of},
    },
    resolve::fetch_projects,
};

const RESULTS: u32 = 20;

#[derive(Clone, Debug, Default)]
pub struct Present {
    pub client: Vec<String>,
    pub server: Vec<String>,
    pub both: Vec<String>,
}

impl Present {
    fn on(&self, side: Side) -> &[String] {
        match side {
            Side::Client => &self.client,
            Side::Server => &self.server,
            Side::Both => &self.both,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Addition {
    pub addons: Vec<NewAddon>,
    pub unavailable: Vec<String>,
}

pub async fn search(
    ctx: &AppContext,
    header: &PackHeader,
    kind: ProjectKind,
    text: &str,
) -> Result<Vec<ModrinthSearchHit>> {
    let client = ModrinthClient::new(ctx.cached_http.clone());
    let loaders = match kind {
        ProjectKind::Mod | ProjectKind::Plugin => kind.loaders(&header.loaders),
        _ => Vec::new(),
    };
    let project_type = match kind {
        ProjectKind::DataPack => ProjectKind::Mod.name(),
        kind => kind.name(),
    };
    let request = ModrinthSearch {
        text: text.to_owned(),
        project_type: project_type.to_owned(),
        loaders: match kind {
            ProjectKind::DataPack => kind.loaders(&header.loaders),
            _ => loaders,
        },
        game_versions: header.minecraft.clone().into_iter().collect(),
        limit: RESULTS,
    };

    client.search(&request).await.into_diagnostic()
}

pub async fn plan_addition(
    ctx: &AppContext,
    header: &PackHeader,
    kind: ProjectKind,
    project: &str,
    present: &Present,
) -> Result<Addition> {
    let client = ModrinthClient::new(ctx.cached_http.clone());
    let wanted = project_of(ctx, &client, project).await?;
    let side = side_of(wanted.client_side, wanted.server_side).unwrap_or_default();
    let mut present = present_ids(&client, present.on(side)).await?;
    if present.contains(project) {
        bail!("it is already there");
    }
    let mut waiting = vec![project.to_owned()];
    let mut addition = Addition::default();
    let mut asked = 0;

    while let Some(id) = waiting.get(asked).cloned() {
        asked += 1;
        let project = project_of(ctx, &client, &id).await?;
        let kind = match (asked, kind) {
            (1, _) | (_, ProjectKind::Plugin) => kind,
            _ => ProjectKind::Mod,
        };
        let versions = compatible_versions(
            ctx,
            project.id.as_str(),
            kind.loaders(&header.loaders),
            header.minecraft.as_deref(),
        )
        .await?;

        let Some(version) = preferred(&versions) else {
            if asked == 1 {
                bail!("{} has no version for this pack", project.title);
            }
            addition.unavailable.push(project.title.clone());
            continue;
        };

        for dependency in required_by(version) {
            if present.insert(dependency.clone()) {
                waiting.push(dependency);
            }
        }
        present.insert(project.id.to_string());
        addition.addons.extend(new_addon(&project, version, kind));
    }

    Ok(addition)
}

async fn present_ids(client: &ModrinthClient, present: &[String]) -> Result<HashSet<String>> {
    let ids: Vec<ModrinthProjectId> = present.iter().cloned().map(ModrinthProjectId).collect();
    let projects = fetch_projects(client, &ids).await.into_diagnostic()?;

    Ok(projects
        .into_iter()
        .map(|project| project.id.0)
        .chain(present.iter().cloned())
        .collect())
}

async fn project_of(
    ctx: &AppContext,
    client: &ModrinthClient,
    id: &str,
) -> Result<ModrinthProject> {
    let id = ModrinthProjectId(id.to_owned());
    let found = ctx
        .modrinth_projects
        .project(client, &id)
        .await
        .into_diagnostic()?;

    match found {
        Some(project) => Ok(project),
        None => Err(miette!("Modrinth has no project `{id}`")),
    }
}

fn preferred(versions: &[ModrinthVersion]) -> Option<&ModrinthVersion> {
    versions
        .iter()
        .find(|version| version.version_type == ModrinthVersionType::Release)
        .or_else(|| versions.first())
}

pub(super) fn required_by(version: &ModrinthVersion) -> impl Iterator<Item = String> + '_ {
    version
        .dependencies
        .iter()
        .filter(|dependency| dependency.dependency_type == ModrinthDependencyType::Required)
        .filter_map(|dependency| Some(dependency.project_id.as_ref()?.0.clone()))
}

fn side_of(client: ModrinthSideSupport, server: ModrinthSideSupport) -> Option<Side> {
    let unsupported = ModrinthSideSupport::Unsupported;
    let supported = |support| {
        matches!(
            support,
            ModrinthSideSupport::Required | ModrinthSideSupport::Optional
        )
    };

    match (client, server) {
        (client, server) if server == unsupported && client != unsupported => Some(Side::Client),
        (client, server) if client == unsupported && server != unsupported => Some(Side::Server),
        (client, server) if supported(client) && supported(server) => Some(Side::Both),
        _ => None,
    }
}

fn new_addon(
    project: &ModrinthProject,
    version: &ModrinthVersion,
    kind: ProjectKind,
) -> Option<NewAddon> {
    Some(NewAddon {
        project_id: project.id.to_string(),
        slug: project.slug.clone(),
        title: project.title.clone(),
        side: side_of(project.client_side, project.server_side),
        folder: kind.folder(),
        loader: kind.declared_loader().map(str::to_owned),
        channel: match version.version_type {
            ModrinthVersionType::Release => None,
            ModrinthVersionType::Beta => Some("beta".to_owned()),
            _ => Some("alpha".to_owned()),
        },
        release: release_of(version)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_modrinth_does_not_state_is_no_side() {
        use ModrinthSideSupport::{Optional, Required, Unknown, Unsupported};

        assert_eq!(side_of(Required, Unsupported), Some(Side::Client));
        assert_eq!(side_of(Unsupported, Optional), Some(Side::Server));
        assert_eq!(side_of(Required, Optional), Some(Side::Both));
        assert_eq!(side_of(Unknown, Unknown), None);
        assert_eq!(side_of(Required, Unknown), None);
    }
}
