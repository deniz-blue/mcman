use std::{path::PathBuf, time::Duration};

use mcman_editing::open::{open_pack, OpenPack};
use mcman_mmc::{
    GameProcess, Instance, LaunchProgress, Launcher, LauncherPlaces, MmcError, NewInstance,
    PendingLaunch,
};
use mcman_ops::{
    convert::pack_file::PackFile,
    play::{
        self, list_instances, pick_instance, ListedInstance, PlayAnswers, PlayOutcome, PlayRequest,
        PlayTarget,
    },
    pull::{
        apply::apply_changes, cache::ChangeCache, change::Change, find_changes, BuiltFolder,
        FolderChanges,
    },
};
use mcman_output::TaskReporter;
use mcman_resolve::{context::AppContext, project::Project};
use miette::{bail, IntoDiagnostic, Result};
use tokio::task::spawn_blocking;

use crate::app::PlayOptions;

const PATIENCE_BEFORE_FORCING: Duration = Duration::from_secs(10);

pub struct PlayedTarget {
    pub manifest: PathBuf,
    pub name: String,
}

pub enum Sighting {
    Game(GameProcess),
    NoGame,
    Preparing(Box<PendingLaunch>),
    LauncherGone,
    NoGameComing,
}

pub async fn listing(
    ctx: &AppContext,
    played: PlayedTarget,
    places: &LauncherPlaces,
) -> Result<PlayOptions> {
    let project = Project::load(played.manifest).await?;
    let reporter = TaskReporter::silent();
    let target = PlayTarget::resolve(ctx, &project, &played.name, &reporter).await?;
    let launchers = Launcher::installed_in(places);
    if launchers.is_empty() {
        bail!("Prism Launcher not found");
    }
    let instances = list_instances(&project, &target, &launchers).await?;

    Ok(PlayOptions {
        target,
        launchers,
        instances,
    })
}

pub async fn pick(played: PlayedTarget, instance: &Instance) -> Result<()> {
    let project = Project::load(played.manifest).await?;

    pick_instance(&project, &played.name, instance).await
}

pub async fn create(played: PlayedTarget, launcher: &Launcher, new: &NewInstance) -> Result<()> {
    let instance = launcher.create_instance(new).await?;

    pick(played, &instance).await
}

pub async fn launch(
    ctx: &AppContext,
    played: PlayedTarget,
    listed: &ListedInstance,
    answers: PlayAnswers,
    cache: &ChangeCache,
) -> Result<PlayOutcome> {
    let project = Project::load(played.manifest).await?;
    let reporter = TaskReporter::silent();
    let request = PlayRequest {
        target: &played.name,
        listed,
        answers,
    };

    play::launch(ctx, &project, &request, cache, &reporter).await
}

pub async fn changes(
    ctx: &AppContext,
    played: PlayedTarget,
    instance: &Instance,
    cache: &ChangeCache,
) -> Result<Option<FolderChanges>> {
    let project = Project::load(played.manifest).await?;
    let Some(built) = BuiltFolder::of_instance(&project, &played.name, instance).await? else {
        return Ok(None);
    };
    let found = find_changes(ctx, &project, &built, cache, &TaskReporter::silent()).await?;

    Ok(Some(found))
}

pub async fn look_for_the_game(
    instance: Instance,
    pending_launch: Option<Box<PendingLaunch>>,
    quiet_limit: Duration,
) -> Result<Sighting> {
    let looked = spawn_blocking(move || {
        let Some(mut pending_launch) = pending_launch else {
            let game = instance.running_game()?;

            return Ok::<_, MmcError>(game.map_or(Sighting::NoGame, Sighting::Game));
        };

        Ok(match pending_launch.progress(quiet_limit)? {
            LaunchProgress::Preparing => Sighting::Preparing(pending_launch),
            LaunchProgress::GameRunning(game) => Sighting::Game(game),
            LaunchProgress::LauncherClosed => Sighting::LauncherGone,
            LaunchProgress::NoGameComing => Sighting::NoGameComing,
        })
    });

    Ok(looked.await.into_diagnostic()??)
}

pub async fn pull(
    ctx: &AppContext,
    played: PlayedTarget,
    file: PackFile,
    found: &FolderChanges,
    taken: &[Change],
) -> Result<(Box<OpenPack>, usize)> {
    let project = Project::load(played.manifest).await?;
    apply_changes(ctx, &project, found, taken).await?;

    Ok((Box::new(open_pack(file)?), taken.len()))
}

pub async fn stop(game: GameProcess) -> Result<()> {
    let stopped = game.stop(PATIENCE_BEFORE_FORCING).await;

    stopped.map(drop).into_diagnostic()
}
