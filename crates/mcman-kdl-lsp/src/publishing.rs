use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use crossbeam_channel::Sender;
use line_index::{LineCol, LineIndex, TextSize};
use lsp_server::{Message, Notification};
use lsp_types::{
    notification::{Notification as _, PublishDiagnostics},
    Diagnostic, DiagnosticSeverity, PublishDiagnosticsParams, Uri,
};
use similar::{capture_diff_slices, Algorithm, DiffTag};
use tokio::{runtime::Handle, task::AbortHandle};

use crate::{documents::OpenDocument, paths, Dialect, DocumentFinding, DocumentSeverity};

const SETTLE: Duration = Duration::from_millis(600);

pub struct Publisher {
    published: HashMap<Uri, Published>,
    sender: Sender<Message>,
    runtime: Handle,
}

struct Published {
    shown: Arc<Mutex<PublishedDocument>>,
    slow_task: Option<AbortHandle>,
    saved_file_task: Option<AbortHandle>,
}

struct PublishedDocument {
    uri: Uri,
    source: &'static str,
    sender: Sender<Message>,
    open: OpenDocument,
    from_text: Vec<DocumentFinding>,
    slow: Vec<DocumentFinding>,
    saved_file: Option<SavedFileFindings>,
    is_closed: bool,
}

struct SavedFileFindings {
    text: Arc<str>,
    findings: Vec<DocumentFinding>,
}

impl Publisher {
    pub fn new(sender: Sender<Message>, runtime: Handle) -> Self {
        Self {
            published: HashMap::new(),
            sender,
            runtime,
        }
    }

    pub fn publish<D: Dialect>(&mut self, uri: Uri, open: OpenDocument, dialect: Arc<D>) {
        let mut from_text = dialect.diagnostics(&open.document);
        from_text.extend(paths::missing(&dialect.root(), &open.document));

        let published = self
            .published
            .entry(uri.clone())
            .or_insert_with(|| Published {
                shown: Arc::new(Mutex::new(PublishedDocument {
                    uri,
                    source: dialect.name(),
                    sender: self.sender.clone(),
                    open: open.clone(),
                    from_text: Vec::new(),
                    slow: Vec::new(),
                    saved_file: None,
                    is_closed: false,
                })),
                slow_task: None,
                saved_file_task: None,
            });
        stop(&mut published.slow_task);

        {
            let mut shown = locked(&published.shown);
            shown.open = open.clone();
            shown.from_text = from_text;
            shown.slow = Vec::new();
            shown.send();
        }

        let shown = Arc::clone(&published.shown);
        let task = self.runtime.spawn(async move {
            tokio::time::sleep(SETTLE).await;
            let slow = dialect.slow_diagnostics(&open.document).await;
            let mut shown = locked(&shown);

            if !slow.is_empty() && shown.open.version == open.version {
                shown.slow = slow;
                shown.send();
            }
        });
        published.slow_task = Some(task.abort_handle());
    }

    pub fn publish_from_saved_file<D: Dialect>(&mut self, uri: &Uri, dialect: Arc<D>) {
        let Some(published) = self.published.get_mut(uri) else {
            return;
        };
        stop(&mut published.saved_file_task);

        let shown = Arc::clone(&published.shown);
        let document = locked(&shown).open.document.clone();
        let task = self.runtime.spawn(async move {
            let findings = dialect.saved_file_diagnostics(&document).await;
            let mut shown = locked(&shown);
            let had_any = shown
                .saved_file
                .as_ref()
                .is_some_and(|saved| !saved.findings.is_empty());

            if had_any || !findings.is_empty() {
                shown.saved_file = Some(SavedFileFindings {
                    text: document.text,
                    findings,
                });
                shown.send();
            }
        });
        published.saved_file_task = Some(task.abort_handle());
    }

    pub fn clear(&mut self, uri: Uri) {
        if let Some(mut published) = self.published.remove(&uri) {
            stop(&mut published.slow_task);
            stop(&mut published.saved_file_task);
            locked(&published.shown).is_closed = true;
        }
        notify(
            &self.sender,
            PublishDiagnosticsParams::new(uri, Vec::new(), None),
        );
    }
}

impl PublishedDocument {
    fn send(&self) {
        if self.is_closed {
            return;
        }
        let from_saved_file = self
            .saved_file
            .iter()
            .flat_map(|saved| on_unchanged_lines(saved, &self.open.document.text));
        let diagnostics = self
            .from_text
            .iter()
            .chain(&self.slow)
            .cloned()
            .chain(from_saved_file)
            .map(|finding| Diagnostic {
                range: self.open.range(&finding.range),
                severity: Some(match finding.severity {
                    DocumentSeverity::Error => DiagnosticSeverity::ERROR,
                    DocumentSeverity::Warning => DiagnosticSeverity::WARNING,
                    DocumentSeverity::Information => DiagnosticSeverity::INFORMATION,
                }),
                source: Some(self.source.to_owned()),
                message: finding.message,
                ..Diagnostic::default()
            })
            .collect();

        notify(
            &self.sender,
            PublishDiagnosticsParams::new(self.uri.clone(), diagnostics, Some(self.open.version)),
        );
    }
}

fn on_unchanged_lines(saved: &SavedFileFindings, now: &str) -> Vec<DocumentFinding> {
    let before: Vec<&str> = saved.text.lines().collect();
    let after: Vec<&str> = now.lines().collect();
    let diff = capture_diff_slices(Algorithm::Myers, &before, &after);
    let before_index = LineIndex::new(&saved.text);
    let after_index = LineIndex::new(now);
    let position = |offset: usize| before_index.line_col(TextSize::new(offset as u32));
    let moved = |range: &Range<usize>| {
        let (start, end) = (position(range.start), position(range.end));
        let unchanged = diff.iter().find(|op| {
            op.tag() == DiffTag::Equal
                && op.old_range().contains(&(start.line as usize))
                && op.old_range().contains(&(end.line as usize))
        })?;
        let line = unchanged.new_range().start + start.line as usize - unchanged.old_range().start;
        let found = after_index.offset(LineCol {
            line: line as u32,
            col: start.col,
        })?;
        let found = usize::from(found);

        Some(found..found + range.len())
    };

    saved
        .findings
        .iter()
        .filter_map(|finding| {
            Some(DocumentFinding {
                range: moved(&finding.range)?,
                ..finding.clone()
            })
        })
        .collect()
}

fn locked(shown: &Mutex<PublishedDocument>) -> MutexGuard<'_, PublishedDocument> {
    shown.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stop(task: &mut Option<AbortHandle>) {
    if let Some(task) = task.take() {
        task.abort();
    }
}

fn notify(sender: &Sender<Message>, params: PublishDiagnosticsParams) {
    let notification = Notification::new(PublishDiagnostics::METHOD.to_owned(), params);
    let _ = sender.send(notification.into());
}
