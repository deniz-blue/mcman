use std::borrow::Borrow;
use std::{future::Future, pin::Pin, sync::mpsc::Sender};

use mcman_resolve::context::AppContext;
use tokio::{
    runtime,
    sync::mpsc::UnboundedReceiver,
    task::{JoinError, LocalSet},
};

use crate::app::App;

pub type WorkerRequest = Box<dyn FnOnce(AppContext) -> Pin<Box<dyn Future<Output = Reply>>> + Send>;
pub type Change = Box<dyn FnOnce(&mut App) + Send>;

pub enum Reply {
    Delivered,
    Apply(Change),
    Crashed(String),
}

pub(crate) fn message(report: impl Borrow<miette::Report>) -> String {
    message_with_reasons(report.borrow(), " ", "; ")
}

pub(crate) fn message_with_a_reason_per_line(report: impl Borrow<miette::Report>) -> String {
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
    command(ctx.clone()).await
}
