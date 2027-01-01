use std::{cmp::Reverse, path::PathBuf};

use mcman_model::{manifest::TargetType, platform::PlatformKind};
use mcman_output::TaskReporter;
use mcman_types::ModLoader;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{
    install::installed::{load_installed, write_installed},
    pull::{cache::ChangeCache, find_changes, BuiltFolder, FolderChanges},
};
use mcman_resolve::{
    context::AppContext,
    project::Project,
    selection::declared_target,
    update::{locked_target, resolve_lockfile},
};

mod build;
pub mod own_files;

const MODS: &str = "mods";

use crate::play::own_files::OwnFiles;
use crate::play::own_files::OwnFilesAnswer;
use build::{build_into_instance, BuildOutcome};
use mcman_mmc::GameProcess;
use mcman_mmc::Instance;
use mcman_mmc::Launcher;
use mcman_mmc::LoaderVersion;
use mcman_mmc::NewInstance;
use mcman_mmc::PendingLaunch;

#[derive(Clone, Debug)]
pub struct PlayTarget {
    pub name: String,
    pub project_name: String,
    pub minecraft: String,
    pub loader: Option<LoaderVersion>,
}

#[derive(Clone, Debug)]
pub struct ListedInstance {
    pub launcher: Launcher,
    pub instance: Instance,
    pub fits_target: bool,
    pub is_picked: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayAnswers {
    pub own_files: Option<OwnFilesAnswer>,
    pub build_over_changes: bool,
}

#[derive(Clone, Copy)]
pub struct PlayRequest<'a> {
    pub target: &'a str,
    pub listed: &'a ListedInstance,
    pub answers: PlayAnswers,
}

pub enum PlayOutcome {
    AlreadyRunning(GameProcess),
    AskAboutOwnFiles(OwnFiles),
    AskAboutChanges(FolderChanges),
    Launched {
        backup: Option<PathBuf>,
        pending_launch: PendingLaunch,
    },
}

impl PlayTarget {
    pub async fn resolve(
        ctx: &AppContext,
        project: &Project,
        target: &str,
        reporter: &TaskReporter,
    ) -> Result<Self> {
        client_target(project, target)?;
        let lockfile = resolve_lockfile(ctx, project, reporter)
            .await?
            .lockfile_unless_broken(target)?;
        let locked = locked_target(&lockfile, target)?;

        let mut minecraft = None;
        let mut loader = None;
        for platform in &locked.platforms {
            let kind = match platform.kind {
                PlatformKind::Minecraft => {
                    minecraft = platform.version.clone();
                    continue;
                }
                PlatformKind::NeoForge => ModLoader::NeoForge,
                PlatformKind::Forge => ModLoader::Forge,
                PlatformKind::Fabric => ModLoader::Fabric,
                PlatformKind::Quilt => ModLoader::Quilt,
                _ => continue,
            };
            let Some(version) = platform.version.clone() else {
                bail!("`{}` needs a version to play", platform.type_name());
            };
            loader = Some(LoaderVersion {
                loader: kind,
                version,
            });
        }
        let Some(minecraft) = minecraft else {
            bail!("`{target}` needs a `platform minecraft` with a version to play");
        };

        let declared = declared_target(&project.flat, target)?;
        let project_name = match declared.scope.meta.get("name") {
            Some(name) => name.clone(),
            None => std::path::absolute(&project.manifest_path)
                .into_diagnostic()?
                .parent()
                .and_then(|folder| folder.file_name())
                .map_or_else(
                    || target.to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                ),
        };

        Ok(Self {
            name: target.to_owned(),
            project_name,
            minecraft,
            loader,
        })
    }

    pub fn fits(&self, instance: &Instance) -> bool {
        let loader_of =
            |version: &Option<LoaderVersion>| version.as_ref().map(|version| version.loader);

        instance.minecraft.as_ref() == Some(&self.minecraft)
            && loader_of(&instance.loader) == loader_of(&self.loader)
    }

    pub fn new_instance(&self, name: &str) -> NewInstance {
        NewInstance {
            name: name.to_owned(),
            minecraft: self.minecraft.clone(),
            loader: self.loader.clone(),
            patches: Vec::new(),
        }
    }
}

pub async fn list_instances(
    project: &Project,
    target: &PlayTarget,
    launchers: &[Launcher],
) -> Result<Vec<ListedInstance>> {
    let installed = load_installed(&project.manifest_path).await?;
    let picked = installed.picked_instance(&target.name);
    let mut listed = Vec::new();

    for launcher in launchers {
        for instance in launcher.instances()? {
            listed.push(ListedInstance {
                launcher: launcher.clone(),
                fits_target: target.fits(&instance),
                is_picked: picked == Some(instance.folder.as_path()),
                instance,
            });
        }
    }
    listed.sort_by_key(|listed| Reverse(listed.fits_target));

    Ok(listed)
}

pub async fn pick_instance(project: &Project, target: &str, instance: &Instance) -> Result<()> {
    client_target(project, target)?;
    let mut installed = load_installed(&project.manifest_path).await?;
    installed.pick_instance(target, &instance.folder);
    write_installed(&project.manifest_path, &installed).await?;

    Ok(())
}

pub async fn launch(
    ctx: &AppContext,
    project: &Project,
    request: &PlayRequest<'_>,
    cache: &ChangeCache,
    reporter: &TaskReporter,
) -> Result<PlayOutcome> {
    let PlayRequest { target, listed, .. } = *request;
    let instance = &listed.instance;
    if let Some(game) = instance.running_game()? {
        return Ok(PlayOutcome::AlreadyRunning(game));
    }

    let built = build_into_instance(ctx, project, request, cache, reporter).await?;
    match built {
        BuildOutcome::AskAboutOwnFiles(own) => Ok(PlayOutcome::AskAboutOwnFiles(own)),
        BuildOutcome::WouldUndoChanges => {
            let built = BuiltFolder::of_instance(project, target, instance)
                .await?
                .ok_or_else(|| miette!("`{target}` has not been built into this instance"))?;
            let changes = find_changes(ctx, project, &built, cache, reporter).await?;

            Ok(PlayOutcome::AskAboutChanges(changes))
        }
        BuildOutcome::Built { backup } => {
            let pending_launch = listed.launcher.launch(instance)?;

            Ok(PlayOutcome::Launched {
                backup,
                pending_launch,
            })
        }
    }
}

fn client_target(project: &Project, target: &str) -> Result<()> {
    let kind = declared_target(&project.flat, target)?.target.kind;
    if kind != TargetType::Client {
        bail!("`{target}` is a {kind} target. Only client targets are played");
    }

    Ok(())
}
