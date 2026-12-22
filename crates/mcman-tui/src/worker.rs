use std::sync::mpsc::Sender;

use mcman_api::modrinth::ModrinthSearchHit;
use mcman_edit::{Entry, PackDocument, PackHeader};
use mcman_ops::{
    context::AppContext,
    editing::{
        look_up, open_pack, plan_addition, plan_save, releases_of, search, write_changes, Addition,
        DatedRelease, OpenPack, PackFile, Present, ProjectKind, Projects, SavePlan,
    },
};
use tokio::{
    runtime,
    sync::mpsc::UnboundedReceiver,
    task::{JoinError, LocalSet},
};

pub enum Command {
    LookUp {
        header: PackHeader,
        entries: Vec<Entry>,
    },
    Search {
        generation: u64,
        header: PackHeader,
        kind: ProjectKind,
        text: String,
    },
    Plan {
        header: PackHeader,
        kind: ProjectKind,
        project: String,
        present: Present,
    },
    Releases {
        project: String,
        loaders: Vec<String>,
        minecraft: Option<String>,
    },
    PlanSave {
        file: PackFile,
        document: Box<dyn PackDocument>,
    },
    Save {
        file: PackFile,
        plan: SavePlan,
    },
}

pub enum Reply {
    LookedUp(Result<Projects, String>),
    Found(u64, Result<Vec<ModrinthSearchHit>, String>),
    Planned(Result<Addition, String>),
    Releases(String, Result<Vec<DatedRelease>, String>),
    SavePlanned(Result<SavePlan, String>),
    Saved(Result<OpenPack, String>),
    Crashed(String),
}

fn message(report: miette::Report) -> String {
    report
        .chain()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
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

pub fn serve(ctx: AppContext, mut commands: UnboundedReceiver<Command>, replies: Sender<Reply>) {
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

async fn answer(ctx: &AppContext, command: Command) -> Reply {
    match command {
        Command::LookUp { header, entries } => {
            Reply::LookedUp(look_up(ctx, &header, &entries).await.map_err(message))
        }
        Command::Search {
            generation,
            header,
            kind,
            text,
        } => {
            let found = search(ctx, &header, kind, &text).await;
            Reply::Found(generation, found.map_err(message))
        }
        Command::Plan {
            header,
            kind,
            project,
            present,
        } => {
            let planned = plan_addition(ctx, &header, kind, &project, &present).await;
            Reply::Planned(planned.map_err(message))
        }
        Command::Releases {
            project,
            loaders,
            minecraft,
        } => {
            let found = releases_of(ctx, &project, loaders, minecraft.as_deref()).await;
            Reply::Releases(project, found.map_err(message))
        }
        Command::PlanSave { file, document } => {
            let planned = plan_save(ctx, &file, document.as_ref()).await;
            Reply::SavePlanned(planned.map_err(message))
        }
        Command::Save { file, plan } => Reply::Saved(save(file, plan).await.map_err(message)),
    }
}

async fn save(file: PackFile, plan: SavePlan) -> miette::Result<OpenPack> {
    write_changes(&plan.changes).await?;
    open_pack(file)
}
