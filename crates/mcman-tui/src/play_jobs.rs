use std::{path::PathBuf, sync::Arc, time::Duration};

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

pub struct PlayCommand {
    pub generation: u64,
    pub manifest: PathBuf,
    pub target: String,
    pub job: PlayJob,
}

pub enum PlayJob {
    List(LauncherPlaces),
    Create(Launcher, NewInstance),
    Pick(Instance),
    Launch {
        listed: ListedInstance,
        answers: PlayAnswers,
        cache: Arc<ChangeCache>,
    },
    LookForTheGame {
        instance: Instance,
        pending_launch: Option<Box<PendingLaunch>>,
        quiet_limit: Duration,
    },
    ListChanges {
        instance: Instance,
        cache: Arc<ChangeCache>,
    },
    Stop(GameProcess),
    Pull {
        file: PackFile,
        found: Arc<FolderChanges>,
        taken: Vec<Change>,
    },
}

pub enum Sighting {
    Game(GameProcess),
    NoGame,
    Preparing(Box<PendingLaunch>),
    LauncherGone,
    NoGameComing,
}

pub enum PlayReply {
    Listed(Result<PlayOptions, String>),
    Created(Result<(), String>),
    Picked(Result<(), String>),
    Launched(Result<PlayOutcome, String>),
    Game(Result<Sighting, String>),
    Changes(Result<Option<FolderChanges>, String>),
    Stopped(Result<(), String>),
    Pulled(Result<(Box<OpenPack>, usize), String>),
}

async fn listing(
    ctx: &AppContext,
    manifest: PathBuf,
    target: &str,
    places: &LauncherPlaces,
) -> Result<PlayOptions> {
    let project = Project::load(manifest).await?;
    let target = PlayTarget::resolve(ctx, &project, target, &TaskReporter::silent()).await?;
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

async fn pick(manifest: PathBuf, target: &str, instance: &Instance) -> Result<()> {
    let project = Project::load(manifest).await?;

    pick_instance(&project, target, instance).await
}

async fn create(
    manifest: PathBuf,
    target: &str,
    launcher: &Launcher,
    new: &NewInstance,
) -> Result<()> {
    let instance = launcher.create_instance(new).await?;

    pick(manifest, target, &instance).await
}

async fn launch(
    ctx: &AppContext,
    manifest: PathBuf,
    request: PlayRequest<'_>,
    cache: &ChangeCache,
) -> Result<PlayOutcome> {
    let project = Project::load(manifest).await?;
    let reporter = TaskReporter::silent();

    play::launch(ctx, &project, &request, cache, &reporter).await
}

async fn changes(
    ctx: &AppContext,
    manifest: PathBuf,
    target: &str,
    instance: &Instance,
    cache: &ChangeCache,
) -> Result<Option<FolderChanges>> {
    let project = Project::load(manifest).await?;
    let Some(built) = BuiltFolder::of_instance(&project, target, instance).await? else {
        return Ok(None);
    };
    let found = find_changes(ctx, &project, &built, cache, &TaskReporter::silent()).await?;

    Ok(Some(found))
}

async fn look_for_the_game(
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

async fn pull(
    ctx: &AppContext,
    manifest: PathBuf,
    file: PackFile,
    found: &FolderChanges,
    taken: &[Change],
) -> Result<(Box<OpenPack>, usize)> {
    let project = Project::load(manifest).await?;
    apply_changes(ctx, &project, found, taken).await?;

    Ok((Box::new(open_pack(file)?), taken.len()))
}

pub async fn run(
    ctx: &AppContext,
    command: PlayCommand,
    message: fn(miette::Report) -> String,
) -> PlayReply {
    let PlayCommand {
        manifest,
        target,
        job,
        ..
    } = command;

    match job {
        PlayJob::List(places) => {
            let listed = listing(ctx, manifest, &target, &places).await;
            PlayReply::Listed(listed.map_err(message))
        }
        PlayJob::Create(launcher, new) => {
            let created = create(manifest, &target, &launcher, &new).await;
            PlayReply::Created(created.map_err(message))
        }
        PlayJob::Pick(instance) => {
            let picked = pick(manifest, &target, &instance).await;
            PlayReply::Picked(picked.map_err(message))
        }
        PlayJob::Launch {
            listed,
            answers,
            cache,
        } => {
            let request = PlayRequest {
                target: &target,
                listed: &listed,
                answers,
            };
            let outcome = launch(ctx, manifest, request, &cache).await;
            PlayReply::Launched(outcome.map_err(message))
        }
        PlayJob::LookForTheGame {
            instance,
            pending_launch,
            quiet_limit,
        } => {
            let seen = look_for_the_game(instance, pending_launch, quiet_limit).await;
            PlayReply::Game(seen.map_err(message))
        }
        PlayJob::ListChanges { instance, cache } => {
            let found = changes(ctx, manifest, &target, &instance, &cache).await;
            PlayReply::Changes(found.map_err(message))
        }
        PlayJob::Stop(game) => {
            let stopped = game.stop(PATIENCE_BEFORE_FORCING).await;
            let stopped = stopped.map(drop).into_diagnostic();
            PlayReply::Stopped(stopped.map_err(message))
        }
        PlayJob::Pull { file, found, taken } => {
            let pulled = pull(ctx, manifest, file, &found, &taken).await;
            PlayReply::Pulled(pulled.map_err(message))
        }
    }
}
