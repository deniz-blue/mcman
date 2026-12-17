#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

use mcman_io::{http::create_base_http_client, request_limit::RequestLimit};
use reqwest_middleware::ClientWithMiddleware;
use tiny_http::{Response, Server};

pub fn http() -> ClientWithMiddleware {
    create_base_http_client(RequestLimit::new(4))
}

pub struct TestServer {
    pub url: String,
    requests: Arc<AtomicUsize>,
}

impl TestServer {
    pub fn serving(files: &[(&str, &[u8])]) -> Self {
        let files: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(path, body)| ((*path).to_owned(), body.to_vec()))
            .collect();
        let server = Server::http("127.0.0.1:0").expect("a free port");
        let url = format!("http://{}", server.server_addr());
        let requests = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&requests);

        thread::spawn(move || {
            for request in server.incoming_requests() {
                counted.fetch_add(1, Ordering::SeqCst);
                let response = match files.get(request.url()) {
                    Some(body) => Response::from_data(body.clone()).boxed(),
                    None => Response::empty(404).boxed(),
                };
                request.respond(response).expect("the client is listening");
            }
        });

        Self { url, requests }
    }

    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}

pub fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("the fixture exists")
}
