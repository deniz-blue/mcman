use std::sync::Arc;

use lsp_server::{Connection, Message, Notification, ProtocolError};
use lsp_types::{
    notification::{
        Cancel, DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument,
        DidSaveTextDocument, Notification as _,
    },
    CodeActionProviderCapability, CompletionOptions, DocumentLinkOptions,
    FoldingRangeProviderCapability, HoverProviderCapability, InitializeParams, NumberOrString,
    OneOf, PositionEncodingKind, ServerCapabilities, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions,
    WorkDoneProgressOptions,
};
use thiserror::Error;
use tokio::runtime::Handle;

use crate::{
    documents::{Documents, Encoding},
    publishing::Publisher,
    requests::Requests,
    Dialect,
};

mod handlers;

#[derive(Debug, Error)]
pub enum ServeError {
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error(transparent)]
    Malformed(#[from] serde_json::Error),
    #[error(transparent)]
    Stream(#[from] std::io::Error),
    #[error(transparent)]
    Stopped(#[from] tokio::task::JoinError),
}

pub(crate) struct LanguageServer<D> {
    dialect: Arc<D>,
    documents: Documents,
    requests: Requests,
    publisher: Publisher,
}

pub fn serve<D: Dialect>(
    connection: &Connection,
    dialect: D,
    runtime: Handle,
) -> Result<(), ServeError> {
    let (id, params) = connection.initialize_start()?;
    let params: InitializeParams = serde_json::from_value(params)?;
    let encoding = chosen_encoding(&params);
    let initialized = serde_json::json!({
        "capabilities": capabilities(encoding),
        "serverInfo": { "name": dialect.name() },
    });
    connection.initialize_finish(id, initialized)?;

    let mut server = LanguageServer {
        dialect: Arc::new(dialect),
        documents: Documents::new(encoding),
        requests: Requests::new(connection.sender.clone(), runtime.clone()),
        publisher: Publisher::new(connection.sender.clone(), runtime),
    };

    for message in &connection.receiver {
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request)? {
                    break;
                }
                server.request(request);
            }
            Message::Notification(notification) => server.notification(notification),
            Message::Response(_) => {}
        }
    }

    Ok(())
}

pub async fn serve_stdio<D: Dialect>(dialect: D) -> Result<(), ServeError> {
    let (connection, threads) = Connection::stdio();
    let runtime = Handle::current();
    let served = tokio::task::spawn_blocking(move || serve(&connection, dialect, runtime)).await;
    threads.join()?;

    served?
}

impl<D: Dialect> LanguageServer<D> {
    fn notification(&mut self, notification: Notification) {
        let Notification { method, params } = notification;

        match method.as_str() {
            DidOpenTextDocument::METHOD => {
                if let Ok(params) = read::<DidOpenTextDocument>(params) {
                    let file = params.text_document;
                    self.changed(file.uri.clone(), file.text, file.version);
                    self.publisher
                        .publish_from_saved_file(&file.uri, self.dialect.clone());
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Ok(mut params) = read::<DidChangeTextDocument>(params) {
                    let file = params.text_document;
                    if let Some(change) = params.content_changes.pop() {
                        self.changed(file.uri, change.text, file.version);
                    }
                }
            }
            DidSaveTextDocument::METHOD => {
                if let Ok(params) = read::<DidSaveTextDocument>(params) {
                    let uri = params.text_document.uri;
                    self.publisher
                        .publish_from_saved_file(&uri, self.dialect.clone());
                }
            }
            DidCloseTextDocument::METHOD => {
                if let Ok(params) = read::<DidCloseTextDocument>(params) {
                    self.documents.close(&params.text_document.uri);
                    self.publisher.clear(params.text_document.uri);
                }
            }
            Cancel::METHOD => {
                if let Ok(params) = read::<Cancel>(params) {
                    self.requests.cancel(match params.id {
                        NumberOrString::Number(id) => id.into(),
                        NumberOrString::String(id) => id.into(),
                    });
                }
            }
            _ => {}
        }
    }

    fn changed(&mut self, uri: lsp_types::Uri, text: String, version: i32) {
        let open = self.documents.set(uri.clone(), text, version);
        self.publisher.publish(uri, open, self.dialect.clone());
    }
}

fn read<N: lsp_types::notification::Notification>(
    params: serde_json::Value,
) -> Result<N::Params, serde_json::Error> {
    serde_json::from_value(params)
}

fn chosen_encoding(params: &InitializeParams) -> Encoding {
    let offers_utf8 = params
        .capabilities
        .general
        .as_ref()
        .and_then(|general| general.position_encodings.as_ref())
        .is_some_and(|offered| offered.contains(&PositionEncodingKind::UTF8));

    if offers_utf8 {
        Encoding::Utf8
    } else {
        Encoding::Utf16
    }
}

fn capabilities(encoding: Encoding) -> ServerCapabilities {
    let position_encoding = match encoding {
        Encoding::Utf8 => PositionEncodingKind::UTF8,
        Encoding::Utf16 => PositionEncodingKind::UTF16,
    };

    ServerCapabilities {
        position_encoding: Some(position_encoding),
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::Supported(true)),
                ..TextDocumentSyncOptions::default()
            },
        )),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some([" ", "=", "\"", "/"].map(str::to_owned).to_vec()),
            ..CompletionOptions::default()
        }),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        inlay_hint_provider: Some(OneOf::Left(true)),
        code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        document_link_provider: Some(DocumentLinkOptions {
            resolve_provider: Some(false),
            work_done_progress_options: WorkDoneProgressOptions::default(),
        }),
        document_symbol_provider: Some(OneOf::Left(true)),
        folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),
        document_formatting_provider: Some(OneOf::Left(true)),
        ..ServerCapabilities::default()
    }
}
