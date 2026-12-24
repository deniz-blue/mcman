#![allow(dead_code)]

mod modrinth;

use std::{path::Path, sync::Arc, thread, time::Duration};

use kdl_language_server::serve;
use lsp_server::{Connection, Message, Notification, Request, RequestId};
use mcman_lsp::McmanDialect;
use mcman_ops::context::AppContext;
use mcman_store::Store;
use serde_json::{json, Value};
use tempfile::TempDir;
use url::Url;

const PATIENCE: Duration = Duration::from_secs(20);
const NOWHERE: &str = "http://127.0.0.1:1";

pub struct Editor {
    client: Connection,
    pub folder: TempDir,
    encoding: String,
    next_id: i32,
    version: i32,
}

impl Editor {
    pub fn start() -> Self {
        Self::offering(&[])
    }

    pub fn with_modrinth() -> Self {
        Self::connected(&[], Some(modrinth::serve()))
    }

    pub fn offering(encodings: &[&str]) -> Self {
        Self::connected(encodings, None)
    }

    fn connected(encodings: &[&str], modrinth: Option<String>) -> Self {
        let folder = tempfile::tempdir().expect("a folder for the pack");
        let (server, client) = Connection::memory();
        let store = folder.path().join(".store");

        thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().expect("a runtime");
            let store = runtime.block_on(Store::open(store)).expect("a store");
            let mut context = AppContext::new(Arc::new(store));
            context.api_urls.modrinth = modrinth.unwrap_or_else(|| NOWHERE.to_owned());
            let dialect = McmanDialect::new(context);
            serve(&server, dialect, runtime.handle().clone()).expect("the server to run");
        });

        let mut editor = Self {
            client,
            folder,
            encoding: String::new(),
            next_id: 0,
            version: 0,
        };
        let initialized = editor.request(
            "initialize",
            json!({ "capabilities": { "general": { "positionEncodings": encodings } } }),
        );
        editor.encoding = initialized["capabilities"]["positionEncoding"]
            .as_str()
            .expect("a position encoding")
            .to_owned();
        editor.notify("initialized", json!({}));

        editor
    }

    pub fn encoding(&self) -> &str {
        &self.encoding
    }

    pub fn uri(&self) -> String {
        file_uri(&self.folder.path().join("mcman.kdl"))
    }

    pub fn open(&mut self, text: &str) -> Vec<Value> {
        self.version += 1;
        let file = json!({ "uri": self.uri(), "languageId": "kdl", "version": self.version, "text": text });
        self.notify("textDocument/didOpen", json!({ "textDocument": file }));

        self.diagnostics()
    }

    pub fn change(&mut self, text: &str) -> Vec<Value> {
        self.version += 1;
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": self.uri(), "version": self.version },
                "contentChanges": [{ "text": text }],
            }),
        );

        self.diagnostics()
    }

    pub fn save(&mut self) -> Vec<Value> {
        self.notify(
            "textDocument/didSave",
            json!({ "textDocument": { "uri": self.uri() } }),
        );

        self.diagnostics()
    }

    pub fn at_cursor(&mut self, method: &str, marked: &str) -> Value {
        let offset = marked.find('|').expect("a cursor in the text");
        let text = marked.replacen('|', "", 1);
        self.open(&text);
        let position = self.position(&text, offset);

        self.request(
            method,
            json!({ "textDocument": { "uri": self.uri() }, "position": position }),
        )
    }

    pub fn completions(&mut self, marked: &str) -> Vec<String> {
        let found = self.at_cursor("textDocument/completion", marked);

        found["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["label"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn position(&self, text: &str, offset: usize) -> Value {
        let before = &text[..offset];
        let line = before.matches('\n').count();
        let on_line = before.rsplit('\n').next().unwrap_or_default();
        let character = match self.encoding.as_str() {
            "utf-8" => on_line.len(),
            _ => on_line.encode_utf16().count(),
        };

        json!({ "line": line, "character": character })
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = RequestId::from(self.next_id);
        let request = Request::new(id.clone(), method.to_owned(), params);
        self.client
            .sender
            .send(request.into())
            .expect("the server is listening");

        loop {
            if let Message::Response(response) = self.receive() {
                if response.id == id {
                    return response.response_result.expect("an answer");
                }
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) {
        let notification = Notification::new(method.to_owned(), params);
        self.client
            .sender
            .send(notification.into())
            .expect("the server is listening");
    }

    pub fn diagnostics(&mut self) -> Vec<Value> {
        loop {
            if let Message::Notification(notification) = self.receive() {
                if notification.method == "textDocument/publishDiagnostics"
                    && notification.params["version"] == self.version
                {
                    return notification.params["diagnostics"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                }
            }
        }
    }

    fn receive(&mut self) -> Message {
        self.client
            .receiver
            .recv_timeout(PATIENCE)
            .expect("the server to answer")
    }
}

fn file_uri(path: &Path) -> String {
    Url::from_file_path(path)
        .expect("an absolute path")
        .to_string()
}
