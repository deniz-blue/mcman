use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, PoisonError},
};

use crossbeam_channel::Sender;
use lsp_server::{ErrorCode, Message, RequestId, Response};
use serde::Serialize;
use tokio::{runtime::Handle, task::AbortHandle};

#[derive(Clone)]
pub struct Requests {
    running: Arc<Mutex<HashMap<RequestId, AbortHandle>>>,
    sender: Sender<Message>,
    runtime: Handle,
}

impl Requests {
    pub fn new(sender: Sender<Message>, runtime: Handle) -> Self {
        Self {
            running: Arc::default(),
            sender,
            runtime,
        }
    }

    pub fn answer(&self, id: RequestId, result: impl Serialize) {
        self.send(Response::new_ok(id, result).into());
    }

    pub fn refuse(&self, id: RequestId, code: ErrorCode, message: &str) {
        self.send(Response::new_err(id, code as i32, message.to_owned()).into());
    }

    pub fn answer_later<T: Serialize>(
        &self,
        id: RequestId,
        work: impl Future<Output = T> + Send + 'static,
    ) {
        let requests = self.clone();
        let mut running = self.lock();
        let task = self.runtime.spawn({
            let id = id.clone();
            async move {
                let result = work.await;
                let is_wanted = requests.lock().remove(&id).is_some();

                if is_wanted {
                    requests.answer(id, result);
                }
            }
        });
        running.insert(id, task.abort_handle());
    }

    pub fn cancel(&self, id: RequestId) {
        if let Some(task) = self.lock().remove(&id) {
            task.abort();
            self.refuse(id, ErrorCode::RequestCanceled, "canceled");
        }
    }

    fn send(&self, message: Message) {
        let _ = self.sender.send(message);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<RequestId, AbortHandle>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
