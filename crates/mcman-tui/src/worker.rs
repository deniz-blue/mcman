use std::{path::PathBuf, sync::mpsc::Sender};

use mcman_edit::{Entry, PackDocument, PackHeader};
use mcman_ops::{
    context::AppContext,
    editing::{
        count_files, find, list_folder, look_up, open, open_pack, picture_bytes, plan_addition,
        plan_save, preview_file, project_page, releases_of, write_changes, Addition,
        AdditionRequest, DatedRelease, DiskItem, Drill, FilePreview, FindRequest, Found, OpenPack,
        PackFile, PageRequest, ProjectPage, Projects, SavePlan,
    },
};
use ratatui_image::sliced::SlicedProtocol;
use tokio::{
    runtime,
    sync::mpsc::UnboundedReceiver,
    task::{spawn_blocking, JoinError, LocalSet},
};

use crate::pictures::{Painter, PictureKey};

pub enum Command {
    LookUp {
        header: PackHeader,
        entries: Vec<Entry>,
    },
    Find {
        generation: u64,
        request: Box<FindRequest>,
    },
    Open {
        generation: u64,
        drill: Drill,
    },
    Plan {
        generation: u64,
        request: Box<AdditionRequest>,
    },
    ProjectPage(PageRequest),
    Picture {
        key: PictureKey,
        painter: Painter,
    },
    Releases {
        project: String,
        loaders: Vec<String>,
        minecraft: Option<String>,
    },
    List(PathBuf),
    Count(PathBuf),
    Preview(PathBuf),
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
    Found(u64, Result<Vec<Found>, String>),
    Planned(u64, Result<Addition, String>),
    Releases(String, Result<Vec<DatedRelease>, String>),
    ProjectPage(PageRequest, Result<Box<ProjectPage>, String>),
    Picture(PictureKey, Result<Box<SlicedProtocol>, String>),
    Listed(PathBuf, Result<Vec<DiskItem>, String>),
    Counted(PathBuf, Result<usize, String>),
    Previewed(PathBuf, Result<FilePreview, String>),
    SavePlanned(Result<SavePlan, String>),
    Saved(Result<OpenPack, String>),
    Crashed(String),
}

fn message(report: miette::Report) -> String {
    let mut parts: Vec<String> = report.chain().map(ToString::to_string).collect();
    parts.dedup();

    parts.join(": ")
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
        Command::Find {
            generation,
            request,
        } => Reply::Found(generation, find(ctx, &request).await.map_err(message)),
        Command::Open { generation, drill } => {
            Reply::Found(generation, open(ctx, &drill).await.map_err(message))
        }
        Command::Plan {
            generation,
            request,
        } => Reply::Planned(
            generation,
            plan_addition(ctx, &request).await.map_err(message),
        ),
        Command::ProjectPage(request) => {
            let page = project_page(ctx, &request).await.map(Box::new);
            Reply::ProjectPage(request, page.map_err(message))
        }
        Command::Picture { key, painter } => {
            let painted = paint(ctx, &key, painter).await.map(Box::new);
            Reply::Picture(key, painted)
        }
        Command::Releases {
            project,
            loaders,
            minecraft,
        } => {
            let found = releases_of(ctx, &project, loaders, minecraft.as_deref()).await;
            Reply::Releases(project, found.map_err(message))
        }
        Command::List(folder) => {
            let listed = list_folder(&folder).await.map_err(message);
            Reply::Listed(folder, listed)
        }
        Command::Count(folder) => {
            let counted = count_files(&folder).await.map_err(message);
            Reply::Counted(folder, counted)
        }
        Command::Preview(path) => {
            let preview = preview_file(&path).map_err(message);
            Reply::Previewed(path, preview)
        }
        Command::PlanSave { file, document } => {
            let planned = plan_save(ctx, &file, document.as_ref()).await;
            Reply::SavePlanned(planned.map_err(message))
        }
        Command::Save { file, plan } => Reply::Saved(save(file, plan).await.map_err(message)),
    }
}

async fn paint(
    ctx: &AppContext,
    key: &PictureKey,
    painter: Painter,
) -> Result<SlicedProtocol, String> {
    let bytes = picture_bytes(ctx, &key.url).await.map_err(message)?;
    let key = key.clone();
    let painted = spawn_blocking(move || painter.paint(&bytes, &key));

    painted.await.map_err(|error| error.to_string())?
}

async fn save(file: PackFile, plan: SavePlan) -> miette::Result<OpenPack> {
    write_changes(&plan.changes).await?;
    open_pack(file)
}
