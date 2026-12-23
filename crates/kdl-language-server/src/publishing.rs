use std::{collections::HashMap, sync::Arc, time::Duration};

use crossbeam_channel::Sender;
use lsp_server::{Message, Notification};
use lsp_types::{
    notification::{Notification as _, PublishDiagnostics},
    Diagnostic, DiagnosticSeverity, PublishDiagnosticsParams, Uri,
};
use tokio::{runtime::Handle, task::AbortHandle};

use crate::{documents::OpenDocument, paths, Dialect, Finding, Severity};

const SETTLE: Duration = Duration::from_millis(600);

pub struct Publisher {
    waiting: HashMap<Uri, AbortHandle>,
    sender: Sender<Message>,
    runtime: Handle,
}

impl Publisher {
    pub fn new(sender: Sender<Message>, runtime: Handle) -> Self {
        Self {
            waiting: HashMap::new(),
            sender,
            runtime,
        }
    }

    pub fn publish<D: Dialect>(&mut self, uri: Uri, open: OpenDocument, dialect: Arc<D>) {
        self.stop(&uri);
        let mut findings = dialect.diagnostics(&open.document);
        findings.extend(paths::missing(dialect.root(), &open.document));
        let source = dialect.name();
        send(&self.sender, &uri, &open, source, &findings);

        let sender = self.sender.clone();
        let task = self.runtime.spawn({
            let uri = uri.clone();
            async move {
                tokio::time::sleep(SETTLE).await;
                let slow = dialect.slow_diagnostics(&open.document).await;

                if !slow.is_empty() {
                    findings.extend(slow);
                    send(&sender, &uri, &open, source, &findings);
                }
            }
        });
        self.waiting.insert(uri, task.abort_handle());
    }

    pub fn clear(&mut self, uri: Uri) {
        self.stop(&uri);
        notify(
            &self.sender,
            PublishDiagnosticsParams::new(uri, Vec::new(), None),
        );
    }

    fn stop(&mut self, uri: &Uri) {
        if let Some(task) = self.waiting.remove(uri) {
            task.abort();
        }
    }
}

fn send(
    sender: &Sender<Message>,
    uri: &Uri,
    open: &OpenDocument,
    source: &str,
    findings: &[Finding],
) {
    let diagnostics = findings
        .iter()
        .map(|finding| Diagnostic {
            range: open.range(&finding.range),
            severity: Some(match finding.severity {
                Severity::Error => DiagnosticSeverity::ERROR,
                Severity::Warning => DiagnosticSeverity::WARNING,
                Severity::Information => DiagnosticSeverity::INFORMATION,
            }),
            source: Some(source.to_owned()),
            message: finding.message.clone(),
            ..Diagnostic::default()
        })
        .collect();

    notify(
        sender,
        PublishDiagnosticsParams::new(uri.clone(), diagnostics, Some(open.version)),
    );
}

fn notify(sender: &Sender<Message>, params: PublishDiagnosticsParams) {
    let notification = Notification::new(PublishDiagnostics::METHOD.to_owned(), params);
    let _ = sender.send(notification.into());
}
