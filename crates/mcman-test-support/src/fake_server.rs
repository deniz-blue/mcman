use std::{
    sync::{Arc, Mutex},
    thread,
};

use tiny_http::{Response, Server};

pub struct FakeServer {
    pub url: String,
    requests: Arc<Mutex<Vec<String>>>,
    bodies: Arc<Mutex<Vec<(String, String)>>>,
    gone: Arc<Mutex<Vec<&'static str>>>,
}

impl FakeServer {
    pub fn start<const N: usize>(routes: [(&'static str, &'static str); N]) -> Self {
        Self::start_with_files(routes, [])
    }

    pub fn start_with_files<const N: usize, const M: usize>(
        routes: [(&'static str, &'static str); N],
        files: [(&'static str, Vec<u8>); M],
    ) -> Self {
        let server = Server::http("127.0.0.1:0").expect("a free port");
        let url = format!("http://{}", server.server_addr());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let routes: Vec<(&str, Vec<u8>)> = routes
            .map(|(path, body)| (path, body.replace("{server}", &url).into_bytes()))
            .into_iter()
            .chain(files)
            .collect();
        let received = Arc::clone(&requests);
        let bodies: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let sent = Arc::clone(&bodies);
        let gone: Arc<Mutex<Vec<&'static str>>> = Arc::default();
        let removed = Arc::clone(&gone);

        thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let requested = request.url().to_owned();
                let path = requested.split('?').next().unwrap_or_default();
                let mut body = String::new();
                let _ = request.as_reader().read_to_string(&mut body);
                sent.lock()
                    .expect("the body list")
                    .push((path.to_owned(), body));
                let is_gone = removed.lock().expect("the gone list").contains(&path);
                let found = routes.iter().find(|(route, _)| *route == path);
                let response = match found.filter(|_| !is_gone) {
                    Some((_, body)) => Response::from_data(body.clone()),
                    None => Response::from_data(Vec::new()).with_status_code(404),
                };
                received.lock().expect("the request list").push(requested);
                let _ = request.respond(response);
            }
        });

        Self {
            url,
            requests,
            bodies,
            gone,
        }
    }

    pub fn stop_serving(&self, path: &'static str) {
        self.gone.lock().expect("the gone list").push(path);
    }

    pub fn bodies_sent_to(&self, path: &str) -> Vec<String> {
        let bodies = self.bodies.lock().expect("the body list");

        bodies
            .iter()
            .filter(|(asked, _)| asked == path)
            .map(|(_, body)| body.clone())
            .collect()
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("the request list").clone()
    }
}
