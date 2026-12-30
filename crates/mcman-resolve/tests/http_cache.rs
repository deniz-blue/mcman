use std::{
    sync::{Arc, Mutex},
    thread,
};

use mcman_io::fs::files_under;
use mcman_test_support::scratch_project::ScratchProject;
use tiny_http::{Header, Response, Server};

const CURSEFORGE_KEY: &str = "a-curseforge-key";
const GITHUB_TOKEN: &str = "a-github-token";

#[tokio::test]
async fn an_answer_to_a_key_is_cached_without_the_key() {
    let server = Server::http("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}", server.server_addr());
    let sent: Arc<Mutex<Vec<String>>> = Arc::default();
    let received = Arc::clone(&sent);
    thread::spawn(move || {
        for request in server.incoming_requests() {
            let secret = request.headers().iter().find(|header| {
                header.field.equiv("x-api-key") || header.field.equiv("authorization")
            });
            let secret = secret.map_or_else(String::new, |header| header.value.to_string());
            received.lock().expect("the list").push(secret);
            let body = if request.url().starts_with("/mods/") {
                r#"{"data":{"id":1,"slug":"x","classId":6,"logo":null,"links":null}}"#
            } else {
                r#"{"tag_name":"v1","assets":[],"published_at":null,"body":null}"#
            };
            let fresh =
                Header::from_bytes("Cache-Control", "private, max-age=60").expect("a header");
            let _ = request.respond(Response::from_string(body).with_header(fresh));
        }
    });
    let scratch = ScratchProject::new("");
    let mut context = scratch.context().await;
    context.api_urls.curseforge = address.clone();
    context.api_urls.github = address;
    context.credentials.curseforge_api_key = Some(CURSEFORGE_KEY.to_owned());
    context.credentials.github_token = Some(GITHUB_TOKEN.to_owned());

    for _ in 0..2 {
        let curseforge = context.curseforge().expect("a key");
        curseforge.mod_by_id(1).await.expect("a mod");
        let github = context.github();
        github.latest_release("o", "r").await.expect("a release");
    }

    assert_eq!(
        *sent.lock().expect("the list"),
        [CURSEFORGE_KEY.to_owned(), format!("Bearer {GITHUB_TOKEN}")]
    );
    let cached = files_under(&context.store.http_cache_path(), &[]).expect("the cache");
    assert!(!cached.is_empty());
    for file in cached {
        let bytes = std::fs::read(&file).expect("a cache file");
        for secret in [CURSEFORGE_KEY, GITHUB_TOKEN] {
            assert!(
                !bytes
                    .windows(secret.len())
                    .any(|part| part == secret.as_bytes()),
                "{secret} is in {}",
                file.display()
            );
        }
    }
}
