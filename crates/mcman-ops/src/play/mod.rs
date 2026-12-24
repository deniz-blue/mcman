use std::{cmp::Reverse, path::PathBuf};

use mcman_model::{manifest::TargetType, platform::Platform};
use mcman_output::TaskReporter;
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::{
    context::AppContext,
    install::{load_installed, write_installed},
    project::{resolve_lockfile, LockUpdate, Project, TargetSelection},
    pull::{find_changes, BuiltFolder, ChangeCache, FolderChanges},
};

mod build;
mod own_files;

const MODS: &str = "mods";

pub use mcman_mmc::{
    GameProcess, Instance, LaunchProgress, Launcher, LauncherKind, LauncherPlaces, Loader,
    LoaderVersion, MmcError, NewInstance, PendingLaunch, Stopped, LAUNCHER_QUIET_LIMIT,
};
pub use own_files::{OwnFiles, OwnFilesAnswer};

use build::{build_into_instance, BuildOutcome};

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
        let LockUpdate { lockfile, broken } = resolve_lockfile(ctx, project, reporter).await?;
        if broken.includes_target(target) {
            broken.into_result()?;
        }
        let locked = lockfile
            .target(target)
            .ok_or_else(|| miette!("`{target}` is missing from the lockfile"))?;

        let mut minecraft = None;
        let mut loader = None;
        for platform in &locked.platforms {
            let (kind, version) = match platform {
                Platform::Minecraft(platform) => {
                    minecraft = platform.version.clone();
                    continue;
                }
                Platform::NeoForge(platform) => (Loader::NeoForge, &platform.loader),
                Platform::Forge(platform) => (Loader::Forge, &platform.loader),
                Platform::Fabric(platform) => (Loader::Fabric, &platform.loader),
                Platform::Quilt(platform) => (Loader::Quilt, &platform.loader),
                _ => continue,
            };
            let Some(version) = version.clone() else {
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

        let project_name = match locked.meta.get("name") {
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

pub async fn play(
    ctx: &AppContext,
    project: &Project,
    target: &str,
    listed: &ListedInstance,
    answers: PlayAnswers,
    cache: &ChangeCache,
    reporter: &TaskReporter,
) -> Result<PlayOutcome> {
    let instance = &listed.instance;
    if let Some(game) = instance.running_game()? {
        return Ok(PlayOutcome::AlreadyRunning(game));
    }

    let built =
        build_into_instance(ctx, project, target, instance, answers, cache, reporter).await?;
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
    let selection = TargetSelection::from_names(vec![target.to_owned()]);
    let flat = selection
        .select(&project.flat)?
        .first()
        .copied()
        .ok_or_else(|| miette!("there is no target named `{target}`"))?;
    let kind = flat.target.kind;
    if kind != TargetType::Client {
        bail!("`{target}` is a {kind} target. Only client targets are played");
    }

    Ok(())
}
