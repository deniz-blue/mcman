use std::{future::Future, panic::resume_unwind};

use mcman_editing::{
    additions::PlannedAddons, picture::picture_bytes, project_page, save::LockProblem,
};
use mcman_model::addons::AddonSource;
use mcman_resolve::context::AppContext;
use ratatui_image::sliced::SlicedProtocol;
use tokio::{
    sync::oneshot::{self, error::TryRecvError},
    task::spawn_blocking,
};

use crate::{
    app::{pages::AddChoices, AfterSaving, App, ProjectView},
    file_preview::{FilePreview, PreviewedFile},
    pictures::{Painter, PictureKey, Pictures},
    worker::{message, Reply, WorkerRequest},
};

pub(crate) const FAILED_UNEXPECTEDLY: &str = "that failed unexpectedly";

pub(crate) struct Awaited<T>(Option<oneshot::Receiver<T>>);

impl<T> Default for Awaited<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Awaited<T> {
    pub(crate) fn is_waiting(&self) -> bool {
        self.0.is_some()
    }
}

impl<T> Awaited<Result<T, String>> {
    pub(crate) fn take_if_arrived(&mut self) -> Option<Result<T, String>> {
        let arrived = match self.0.as_mut()?.try_recv() {
            Ok(arrived) => arrived,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Closed) => Err(FAILED_UNEXPECTEDLY.to_owned()),
        };
        self.0 = None;

        Some(arrived)
    }
}

pub(crate) struct QuickAdd {
    pub awaited: Awaited<Result<PlannedAddons, String>>,
    pub add_choices: AddChoices,
    pub addon: AddonSource,
}

#[derive(Default)]
pub(crate) struct Jobs {
    pub queued: Vec<WorkerRequest>,
    generations: u64,
    pub busy: Option<&'static str>,
    pub quick_add: Option<QuickAdd>,
    pub after_saving: Option<AfterSaving>,
    pub lock_problem: Option<LockProblem>,
}

impl Jobs {
    pub(crate) fn ask_then<T, W>(
        &mut self,
        work: impl FnOnce(AppContext) -> W + Send + 'static,
        then: impl FnOnce(&mut App, T) + Send + 'static,
    ) where
        T: Send + 'static,
        W: Future<Output = T> + 'static,
    {
        self.queued.push(Box::new(move |ctx| {
            Box::pin(async move {
                let done = work(ctx).await;

                Reply::Apply(Box::new(move |app| then(app, done)))
            })
        }));
    }

    pub(crate) fn ask_while_awaited<T, W>(
        &mut self,
        work: impl FnOnce(AppContext) -> W + Send + 'static,
    ) -> Awaited<T>
    where
        T: Send + 'static,
        W: Future<Output = T> + 'static,
    {
        let (mut answer, awaited) = oneshot::channel();
        self.queued.push(Box::new(move |ctx| {
            Box::pin(async move {
                tokio::select! {
                    found = work(ctx) => drop(answer.send(found)),
                    () = answer.closed() => {}
                }

                Reply::Delivered
            })
        }));

        Awaited(Some(awaited))
    }

    pub(crate) fn ask_blocking_while_awaited<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Awaited<T> {
        self.ask_while_awaited(move |_| run_blocking(work))
    }

    pub(crate) fn ask_blocking_then<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.ask_then(move |_| run_blocking(work), then);
    }

    pub(crate) fn ask_for_the_preview(
        &mut self,
        file: PreviewedFile,
    ) -> Awaited<Result<FilePreview, String>> {
        self.ask_blocking_while_awaited(move || file.preview().map_err(message))
    }

    pub(crate) fn next_generation(&mut self) -> u64 {
        self.generations += 1;

        self.generations
    }

    pub(crate) fn ask_for_the_page(&mut self, view: &mut ProjectView) {
        if !view.is_asked_for {
            view.is_asked_for = true;
            view.waits_to_be_opened = false;
            let request = view.request.clone();
            view.awaited = self.ask_while_awaited(move |ctx| async move {
                let page = project_page::load(&ctx, &request).await;
                page.map(Box::new).map_err(message)
            });
        }
    }

    pub(crate) fn ask_for_pictures(&mut self, pictures: &mut Pictures) {
        let Some(painter) = pictures.painter().cloned() else {
            return;
        };
        for key in pictures.take_asked() {
            let (wanted, painter) = (key.clone(), painter.clone());
            self.ask_then(
                move |ctx| async move { paint(&ctx, wanted, painter).await.map(Box::new) },
                move |app, painted| app.ui.pictures.arrived(key, painted),
            );
        }
    }
}

async fn run_blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let done = spawn_blocking(work).await;

    done.unwrap_or_else(|error| resume_unwind(error.into_panic()))
}

async fn paint(
    ctx: &AppContext,
    key: PictureKey,
    painter: Painter,
) -> Result<SlicedProtocol, String> {
    let bytes = picture_bytes(ctx, &key.url).await.map_err(message)?;
    let picture = spawn_blocking(move || painter.paint(&bytes, &key));

    picture.await.map_err(|error| error.to_string())?
}
