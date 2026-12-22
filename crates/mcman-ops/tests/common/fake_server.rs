use std::{
    sync::{Arc, Mutex},
    thread,
};

use tiny_http::{Response, Server};

pub struct FakeServer {
    pub url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl FakeServer {
    pub fn start<const N: usize>(routes: [(&'static str, &'static str); N]) -> Self {
        let server = Server::http("127.0.0.1:0").expect("a free port");
        let url = format!("http://{}", server.server_addr());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let routes = routes.map(|(path, body)| (path, body.replace("{server}", &url)));
        let received = Arc::clone(&requests);

        thread::spawn(move || {
            for request in server.incoming_requests() {
                let requested = request.url().to_owned();
                let path = requested.split('?').next().unwrap_or_default();
                let response = match routes.iter().find(|(route, _)| *route == path) {
                    Some((_, body)) => Response::from_string(body),
                    None => Response::from_string("").with_status_code(404),
                };
                received.lock().expect("the request list").push(requested);
                let _ = request.respond(response);
            }
        });

        Self { url, requests }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("the request list").clone()
    }
}
