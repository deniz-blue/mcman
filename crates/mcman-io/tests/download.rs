use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

use mcman_io::{
    http::{create_base_http_client, DownloadBody, DownloadError},
    request_limit::RequestLimit,
};
use tiny_http::{Response, Server};

const BODY: &[u8] = b"file contents";

fn serve_body() -> (String, Arc<AtomicUsize>) {
    let server = Server::http("127.0.0.1:0").expect("a free port");
    let url = format!("http://{}/file", server.server_addr());
    let requests = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&requests);

    thread::spawn(move || {
        for request in server.incoming_requests() {
            counted.fetch_add(1, Ordering::SeqCst);
            request
                .respond(Response::from_data(BODY))
                .expect("a client");
        }
    });

    (url, requests)
}

#[tokio::test]
async fn a_body_of_another_size_than_expected_is_rejected() {
    let (url, requests) = serve_body();
    let http = create_base_http_client(RequestLimit::new(1));

    let mut body = DownloadBody::open(&http, &url, Some(3), None)
        .await
        .unwrap();
    while body.next_chunk().await.unwrap().is_some() {}

    assert!(matches!(body.finish(), Err(DownloadError::Size { .. })));
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}
