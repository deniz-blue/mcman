use std::borrow::Borrow;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

use mcman_check::{report::check_targets, summary::CheckSummary};
use mcman_edit::{Entry, ModrinthPin, PackDocument, PackHeader, ReleaseFile};
use mcman_editing::{
    additions::{complete_downloads, plan_modrinth, plan_resolved, PlannedAddons},
    candidate::Candidate,
    describe::{self, listed_addons, Descriptions},
    disk::{count_files, list_folder, preview_file, DiskItem, FilePreview},
    download::download_release,
    find::{self, open, FindRequest, GitHubListing, SearchResult},
    lock::{locked_versions, LockedVersions},
    lookup::{identify_files, look_up, Projects},
    open::{open_pack, OpenPack},
    picture::picture_bytes,
    platform_versions::{self, PlatformVersion},
    project_page::{self, PageRequest, ProjectPage},
    save::{plan_save, write_pack, SavePlan},
    save_as,
};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_model::{
    addons::{Addon, AddonSource},
    project_kind::ProjectKind,
};
use mcman_ops::{
    convert::pack_file::{pack_at, PackFile},
    project::targets,
};
use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, selection::TargetSelection,
};
use miette::miette;
use ratatui_image::sliced::SlicedProtocol;
use tokio::{
    runtime,
    sync::mpsc::UnboundedReceiver,
    task::{spawn_blocking, JoinError, LocalSet},
};

use crate::{
    app::VersionsWanted,
    pictures::{Painter, PictureKey},
    play_jobs::{self, PlayCommand, PlayReply},
};

pub enum WorkerRequest {
    LookUp {
        header: PackHeader,
        entries: Vec<Entry>,
    },
    IdentifyFiles(Vec<String>),
    DescribeRows(Vec<AddonSource>),
    DescribeOpened(Box<AddonSource>),
    Find {
        generation: u64,
        request: Box<FindRequest>,
    },
    Open {
        generation: u64,
        listing: GitHubListing,
    },
    Plan {
        generation: u64,
        command: Box<PlanCommand>,
    },
    ProjectPage(PageRequest),
    PlatformVersions(VersionsWanted),
    Picture {
        key: PictureKey,
        painter: Painter,
    },
    Disk(DiskRead),
    Save(SaveCommand),
    Download {
        release: ReleaseFile,
        folder: PathBuf,
    },
    Play(Box<PlayCommand>),
    Manifest(ManifestCommand),
    Reload(PackFile),
}

pub struct PlanCommand {
    pub header: PackHeader,
    pub kind: ProjectKind,
    pub candidate: Candidate,
    pub present: Vec<Addon>,
    pub manifest: PathBuf,
    pub listed_checksums: &'static [ChecksumAlgorithm],
}

pub enum DiskRead {
    List(PathBuf),
    Count(PathBuf),
    Preview(PathBuf),
}

pub enum SaveCommand {
    Plan {
        file: PackFile,
        document: Box<dyn PackDocument>,
    },
    Write {
        file: PackFile,
        plan: SavePlan,
    },
    WriteAs {
        file: PackFile,
        document: Box<dyn PackDocument>,
        output: PathBuf,
    },
}

pub enum ManifestCommand {
    Build { manifest: PathBuf, target: String },
    ReadLockfile(PathBuf),
    Check(PathBuf),
}

impl PlanCommand {
    async fn answer(&self, ctx: &AppContext) -> miette::Result<PlannedAddons> {
        let (header, kind, candidate) = (&self.header, self.kind, &self.candidate);
        let mut planned = match &candidate.source {
            AddonSource::Modrinth(addon) => {
                plan_modrinth(ctx, header, kind, addon, &self.present).await?
            }
            _ => vec![Ok(plan_resolved(
                ctx,
                header,
                kind,
                candidate,
                &self.manifest,
            )
            .await?)],
        };
        complete_downloads(ctx, &mut planned, self.listed_checksums).await?;

        Ok(planned)
    }
}

impl DiskRead {
    async fn answer(self) -> Reply {
        let read = spawn_blocking(move || match self {
            Self::List(folder) => {
                let listed = list_folder(&folder).map_err(message);
                Reply::Listed(folder, listed)
            }
            Self::Count(folder) => {
                let counted = count_files(&folder).map_err(message);
                Reply::Counted(folder, counted)
            }
            Self::Preview(path) => {
                let preview = preview_file(&path).map_err(message);
                Reply::Previewed(path, preview)
            }
        });

        read.await.unwrap_or_else(crashed)
    }
}

impl SaveCommand {
    async fn answer(self, ctx: &AppContext) -> Reply {
        match self {
            Self::Plan { file, document } => {
                let planned = plan_save(ctx, &file, document.as_ref()).await;
                Reply::SavePlanned(planned.map_err(message))
            }
            Self::Write { file, plan } => Reply::Saved(save(file, plan).await.map_err(message)),
            Self::WriteAs {
                file,
                document,
                output,
            } => {
                let saved = save_and_open_as(ctx, &file, document.as_ref(), &output).await;
                Reply::SavedAs(output, saved.map_err(message))
            }
        }
    }
}

impl ManifestCommand {
    async fn answer(self, ctx: &AppContext) -> Reply {
        match self {
            Self::Build { manifest, target } => {
                let built = build_target(ctx, manifest, target.clone()).await;
                Reply::Built(target, built.map_err(message))
            }
            Self::ReadLockfile(manifest) => {
                Reply::LockfileRead(locked_versions(&manifest).map_err(message))
            }
            Self::Check(manifest) => Reply::Checked(check(ctx, manifest).await.map_err(message)),
        }
    }
}

pub enum Reply {
    LookedUp(Result<Projects, String>),
    FilesIdentified(Result<HashMap<String, ModrinthPin>, String>),
    Described(Descriptions),
    Found(u64, Result<Vec<SearchResult>, String>),
    Planned(u64, Result<PlannedAddons, String>),
    ProjectPage(PageRequest, Result<Box<ProjectPage>, String>),
    PlatformVersions(VersionsWanted, Result<Vec<PlatformVersion>, String>),
    Picture(PictureKey, Result<Box<SlicedProtocol>, String>),
    Listed(PathBuf, Result<Vec<DiskItem>, String>),
    Counted(PathBuf, Result<usize, String>),
    Previewed(PathBuf, Result<FilePreview, String>),
    SavePlanned(Result<SavePlan, String>),
    Saved(Result<OpenPack, String>),
    SavedAs(PathBuf, Result<OpenPack, String>),
    Downloaded(Result<PathBuf, String>),
    Play(u64, PlayReply),
    Built(String, Result<(), String>),
    LockfileRead(Result<LockedVersions, String>),
    Checked(Result<(CheckSummary, Option<String>), String>),
    Reloaded(Result<OpenPack, String>),
    Crashed(String),
}

fn message(report: impl Borrow<miette::Report>) -> String {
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
        WorkerRequest::Find {
            generation,
            request,
        } => Reply::Found(
            generation,
            find::search(ctx, &request).await.map_err(message),
        ),
        WorkerRequest::Open {
            generation,
            listing,
        } => Reply::Found(generation, open(ctx, &listing).await.map_err(message)),
        WorkerRequest::Plan {
            generation,
            command,
        } => Reply::Planned(generation, command.answer(ctx).await.map_err(message)),
        WorkerRequest::ProjectPage(request) => {
            let page = project_page::load(ctx, &request).await.map(Box::new);
            Reply::ProjectPage(request, page.map_err(message))
        }
        WorkerRequest::PlatformVersions(wanted) => {
            let minecraft = wanted.minecraft.as_deref();
            let found = platform_versions::list(ctx, wanted.platform, minecraft).await;
            Reply::PlatformVersions(wanted, found.map_err(message))
        }
        WorkerRequest::Picture { key, painter } => {
            let painted = paint(ctx, &key, painter).await.map(Box::new);
            Reply::Picture(key, painted)
        }
        WorkerRequest::Disk(read) => read.answer().await,
        WorkerRequest::Save(save) => save.answer(ctx).await,
        WorkerRequest::Download { release, folder } => {
            let saved = download_release(ctx, &release, &folder).await;
            Reply::Downloaded(saved.map_err(message))
        }
        WorkerRequest::Play(command) => {
            let generation = command.generation;
            Reply::Play(
                generation,
                play_jobs::run(ctx, *command, message_with_a_reason_per_line).await,
            )
        }
        WorkerRequest::Manifest(command) => command.answer(ctx).await,
        WorkerRequest::Reload(file) => Reply::Reloaded(open_pack(file).map_err(message)),
    }
}

async fn save_and_open_as(
    ctx: &AppContext,
    file: &PackFile,
    document: &dyn PackDocument,
    output: &Path,
) -> miette::Result<OpenPack> {
    save_as::write(ctx, file, document, output, &TaskReporter::silent()).await?;
    let saved = pack_at(output)
        .ok_or_else(|| miette!("`{}` was written but does not open", output.display()))?;

    open_pack(saved)
}

async fn build_target(ctx: &AppContext, manifest: PathBuf, target: String) -> miette::Result<()> {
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

async fn check(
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

async fn paint(
    ctx: &AppContext,
    key: &PictureKey,
    painter: Painter,
) -> Result<SlicedProtocol, String> {
    let bytes = picture_bytes(ctx, &key.url).await.map_err(message)?;
    let key = key.clone();
    let picture = spawn_blocking(move || painter.paint(&bytes, &key));

    picture.await.map_err(|error| error.to_string())?
}

async fn save(file: PackFile, plan: SavePlan) -> miette::Result<OpenPack> {
    write_pack(&file, &plan.changes).await?;
    open_pack(file)
}
