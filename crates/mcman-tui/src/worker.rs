use std::borrow::Borrow;
use std::{collections::HashMap, future::Future, path::PathBuf, pin::Pin, sync::mpsc::Sender};

use mcman_check::{report::check_targets, summary::CheckSummary};
use mcman_edit::{Entry, PackHeader};
use mcman_editing::{
    describe::{self, listed_addons, Descriptions},
    lookup::{look_up, VersionsByEntry},
};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use mcman_ops::project::targets;
use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, modrinth_versions::identify_files, project::Project, reuse::LockfileReuse,
    selection::TargetSelection,
};
use tokio::{
    runtime,
    sync::mpsc::UnboundedReceiver,
    task::{JoinError, LocalSet},
};

use crate::{
    app::App,
    play_jobs::{self, PlayCommand, PlayReply},
};

pub type Job = Box<dyn FnOnce(AppContext) -> Pin<Box<dyn Future<Output = Reply>>> + Send>;
pub type Change = Box<dyn FnOnce(&mut App) + Send>;

pub enum WorkerRequest {
    Run(Job),
    LookUp {
        header: PackHeader,
        entries: Vec<Entry>,
    },
    IdentifyFiles(Vec<String>),
    DescribeRows(Vec<AddonSource>),
    DescribeOpened(Box<AddonSource>),
    Play(Box<PlayCommand>),
}

impl PlayCommand {
    async fn answer(self, ctx: &AppContext) -> Reply {
        let generation = self.generation;
        let reply = play_jobs::run(ctx, self, message_with_a_reason_per_line).await;

        Reply::Play(generation, reply)
    }
}

pub enum Reply {
    Delivered,
    Apply(Change),
    LookedUp(Result<VersionsByEntry, String>),
    FilesIdentified(Result<HashMap<String, ModrinthAddon>, String>),
    Described(Descriptions),
    Play(u64, PlayReply),
    Crashed(String),
}

pub(crate) fn message(report: impl Borrow<miette::Report>) -> String {
    message_with_reasons(report.borrow(), " ", "; ")
}

fn message_with_a_reason_per_line(report: impl Borrow<miette::Report>) -> String {
    message_with_reasons(report.borrow(), "\n", "\n")
}

fn message_with_reasons(report: &miette::Report, before: &str, between: &str) -> String {
    let mut parts: Vec<String> = report.chain().map(ToString::to_string).collect();
    parts.dedup();
    let mut message = parts.join(": ");
    let reasons = reasons_of(report);
    if !reasons.is_empty() {
        message.push(':');
        message.push_str(before);
        message.push_str(&reasons.join(between));
    }

    message
}

fn reasons_of(report: &miette::Report) -> Vec<String> {
    report
        .related()
        .into_iter()
        .flatten()
        .map(|reason| {
            let source = reason.source_code().or_else(|| report.source_code());
            let label = reason.labels().and_then(|mut labels| labels.next());
            let line = source
                .zip(label)
                .and_then(|(source, label)| source.read_span(label.inner(), 0, 0).ok())
                .map(|found| found.line() + 1);

            match line {
                Some(line) => format!("line {line}: {reason}"),
                None => reason.to_string(),
            }
        })
        .collect()
}

fn crashed(error: JoinError) -> Reply {
    let message = match error.try_into_panic() {
        Ok(panic) => match panic.downcast::<String>() {
            Ok(message) => *message,
            Err(panic) => panic
                .downcast_ref::<&str>()
                .copied()
                .unwrap_or_default()
                .to_owned(),
        },
        Err(error) => error.to_string(),
    };

    Reply::Crashed(message)
}

pub fn serve(
    ctx: &AppContext,
    mut commands: UnboundedReceiver<WorkerRequest>,
    replies: &Sender<Reply>,
) {
    let runtime = runtime::Builder::new_current_thread().enable_all().build();
    let Ok(runtime) = runtime else {
        return;
    };
    let tasks = LocalSet::new();

    tasks.block_on(&runtime, async {
        while let Some(command) = commands.recv().await {
            let (ctx, replies) = (ctx.clone(), replies.clone());
            let task = tokio::task::spawn_local(async move { answer(&ctx, command).await });
            tokio::task::spawn_local(async move {
                let _ = replies.send(task.await.unwrap_or_else(crashed));
            });
        }
    });
}

pub async fn answer(ctx: &AppContext, command: WorkerRequest) -> Reply {
    match command {
        WorkerRequest::Run(job) => job(ctx.clone()).await,
        WorkerRequest::LookUp { header, entries } => {
            Reply::LookedUp(look_up(ctx, &header, &entries).await.map_err(message))
        }
        WorkerRequest::IdentifyFiles(hashes) => {
            Reply::FilesIdentified(identify_files(ctx, &hashes).await.map_err(message))
        }
        WorkerRequest::DescribeRows(addons) => Reply::Described(listed_addons(ctx, &addons).await),
        WorkerRequest::DescribeOpened(addon) => {
            Reply::Described(describe::all(ctx, std::slice::from_ref(&*addon)).await)
        }
        WorkerRequest::Play(command) => command.answer(ctx).await,
    }
}

pub(crate) async fn build_target(
    ctx: &AppContext,
    manifest: PathBuf,
    target: String,
) -> miette::Result<()> {
    let project = Project::load(manifest).await?;
    let selection = TargetSelection::from_names(vec![target]);

    targets::build(
        ctx,
        &project,
        &selection,
        &LockfileReuse::Prefer,
        &TaskReporter::silent(),
    )
    .await
    .map(drop)
}

pub(crate) async fn check_targets_of(
    ctx: &AppContext,
    manifest: PathBuf,
) -> miette::Result<(CheckSummary, Option<String>)> {
    let project = Project::load(manifest).await?;
    let selection = TargetSelection::All;
    let report = check_targets(ctx, &project, &selection, &TaskReporter::silent()).await?;
    let summary = CheckSummary::of(&report.targets);
    let problem = report.broken.into_all_errors().err().map(message);

    Ok((summary, problem))
}
