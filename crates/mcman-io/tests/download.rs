use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    download::{download_file, FileDownload},
    fs::write_atomically,
    http::create_base_http_client,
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

fn sha256_of_body() -> Checksums {
    Checksums::of_bytes(ChecksumAlgorithm::Sha256, BODY)
}

#[tokio::test]
async fn without_checksums_an_existing_file_is_downloaded_over() {
    let (url, requests) = serve_body();
    let http = create_base_http_client(RequestLimit::new(1));
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("file");
    write_atomically(&destination, b"old").await.unwrap();

    let result = download_file(&http, &url, &destination, None, None).await;

    assert!(matches!(result.unwrap(), FileDownload::Downloaded(_)));
    assert_eq!(std::fs::read(&destination).unwrap(), BODY);
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_matching_file_of_the_expected_size_is_kept_without_a_request() {
    let (url, requests) = serve_body();
    let http = create_base_http_client(RequestLimit::new(1));
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("file");
    write_atomically(&destination, BODY).await.unwrap();

    let result = download_file(
        &http,
        &url,
        &destination,
        Some(BODY.len() as u64),
        Some(&sha256_of_body()),
    )
    .await;

    assert!(matches!(result.unwrap(), FileDownload::AlreadyPresent));
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_wrong_expected_size_fails_and_keeps_the_old_file() {
    let (url, _) = serve_body();
    let http = create_base_http_client(RequestLimit::new(1));
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("file");
    write_atomically(&destination, b"old").await.unwrap();

    let result = download_file(&http, &url, &destination, Some(3), None).await;

    assert!(result.is_err());
    assert_eq!(std::fs::read(&destination).unwrap(), b"old");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}
