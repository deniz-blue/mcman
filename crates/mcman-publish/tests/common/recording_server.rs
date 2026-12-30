use std::{
    sync::{Arc, Mutex},
    thread,
};

use tiny_http::{Response, Server};

#[derive(Clone, Debug)]
pub struct Received {
    pub line: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Received {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub struct RecordingServer {
    pub url: String,
    received: Arc<Mutex<Vec<Received>>>,
}

impl RecordingServer {
    pub fn start(answer: impl Fn(&str) -> (u16, String) + Send + 'static) -> Self {
        let server = Server::http("127.0.0.1:0").expect("a free port");
        let url = format!("http://{}", server.server_addr());
        let received = Arc::<Mutex<Vec<Received>>>::default();
        let (base, record) = (url.clone(), Arc::clone(&received));

        thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let requested = request.url().to_owned();
                let path = requested.split('?').next().unwrap_or_default();
                let line = format!("{} {path}", request.method());
                let headers = request
                    .headers()
                    .iter()
                    .map(|header| (header.field.to_string(), header.value.to_string()))
                    .collect();
                let mut body = Vec::new();
                request
                    .as_reader()
                    .read_to_end(&mut body)
                    .expect("the request body");
                let (status, answer) = answer(&line);
                record.lock().expect("unpoisoned").push(Received {
                    line,
                    url: requested,
                    headers,
                    body,
                });
                let response = Response::from_data(answer.replace("{server}", &base).into_bytes())
                    .with_status_code(status);
                let _ = request.respond(response);
            }
        });

        Self { url, received }
    }

    pub fn requests(&self) -> Vec<Received> {
        self.received.lock().expect("unpoisoned").clone()
    }

    pub fn lines(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .map(|received| received.line)
            .collect()
    }
}
