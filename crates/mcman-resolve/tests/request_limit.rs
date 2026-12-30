use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

use futures::future::try_join_all;
use mcman_io::location::Location;
use mcman_resolve::context::REQUESTS_IN_FLIGHT;
use mcman_test_support::scratch_project::ScratchProject;

const BODY: &str = "body";
const BODY_DELAY: Duration = Duration::from_millis(50);

#[derive(Default)]
struct RequestCount {
    open: AtomicUsize,
    peak: AtomicUsize,
}

fn serve_slow_bodies() -> (String, Arc<RequestCount>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}", listener.local_addr().expect("its address"));
    let count = Arc::new(RequestCount::default());
    let counted = Arc::clone(&count);

    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.expect("a connection");
            let count = Arc::clone(&counted);
            thread::spawn(move || answer(stream, &count));
        }
    });

    (address, count)
}

fn answer(mut stream: TcpStream, count: &RequestCount) {
    let mut reader = BufReader::new(stream.try_clone().expect("a second handle"));
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if reader.read_line(&mut head).expect("a header line") == 0 {
            return;
        }
    }

    let open = count.open.fetch_add(1, Ordering::SeqCst) + 1;
    count.peak.fetch_max(open, Ordering::SeqCst);
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        BODY.len()
    )
    .expect("the headers are sent");
    thread::sleep(BODY_DELAY);
    count.open.fetch_sub(1, Ordering::SeqCst);
    stream.write_all(BODY.as_bytes()).expect("the body is sent");
}

#[tokio::test]
async fn both_clients_together_keep_to_one_limit_until_each_body_is_read() {
    let (server, count) = serve_slow_bodies();
    let project = ScratchProject::new("");
    let context = project.context().await;
    let requests = (0..REQUESTS_IN_FLIGHT * 8).map(|number| {
        let client = match number % 2 {
            0 => &context.http,
            _ => &context.cached_http,
        };
        let location = Location::from(format!("{server}/{number}"));
        async move { location.read_bytes(client).await }
    });

    let bodies = try_join_all(requests).await.expect("every request answers");

    assert!(bodies.iter().all(|body| body == BODY.as_bytes()));
    assert_eq!(count.peak.load(Ordering::SeqCst), REQUESTS_IN_FLIGHT);
}
