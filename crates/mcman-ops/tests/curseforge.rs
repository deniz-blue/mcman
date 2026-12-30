mod common;

use common::building::build_all_with;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
};

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_resolve::{context::AppContext, reuse::LockfileReuse};
use mcman_test_support::scratch_project::ScratchProject;
use miette::{Diagnostic, Report};

const JAR: &str = "jar bytes";
const KEY: &str = "test-key";

fn fake_curseforge(allows_download: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}", listener.local_addr().expect("its address"));
    let download_url = if allows_download {
        format!(r#""{address}/x.jar""#)
    } else {
        "null".to_owned()
    };
    let files = format!(
        r#"{{"data":[{{"id":123,"fileName":"x.jar","fileLength":{},"downloadUrl":{download_url},"hashes":[]}}]}}"#,
        JAR.len()
    );

    thread::spawn(move || {
        for stream in listener.incoming() {
            answer(stream.expect("a connection"), &files);
        }
    });

    address
}

fn answer(mut stream: TcpStream, files: &str) {
    let mut reader = BufReader::new(stream.try_clone().expect("a second handle"));
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if reader.read_line(&mut head).expect("a header line") == 0 {
            return;
        }
    }
    let head = head.to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .map_or(0, |length| length.trim().parse().expect("a length"));
    reader
        .read_exact(&mut vec![0; length])
        .expect("the request body");

    let (status, body) = if head.starts_with("get /x.jar ") {
        ("200 OK", JAR)
    } else if head.contains(&format!("x-api-key: {KEY}")) {
        ("200 OK", files)
    } else {
        ("403 Forbidden", "")
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("the response is sent");
}

fn project_including_a_curseforge_mod() -> ScratchProject {
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
include packwiz "./pack/pack.toml"
target out path="./out"
"#,
    );
    let sha256 = |text: &str| ChecksumAlgorithm::Sha256.digest(text.as_bytes());
    let metafile = format!(
        r#"
name = "X Mod"
filename = "x.jar"
side = "both"

[download]
hash-format = "sha1"
hash = "{}"
mode = "metadata:curseforge"

[update.curseforge]
file-id = 123
project-id = 456
"#,
        ChecksumAlgorithm::Sha1.digest(JAR.as_bytes())
    );
    let index = format!(
        r#"
hash-format = "sha256"

[[files]]
file = "mods/x.pw.toml"
hash = "{}"
metafile = true
"#,
        sha256(&metafile)
    );
    let pack = format!(
        r#"
name = "Pack"
pack-format = "packwiz:1.1.0"

[index]
file = "index.toml"
hash-format = "sha256"
hash = "{}"

[versions]
minecraft = "1.21.1"
"#,
        sha256(&index)
    );
    project.write("pack/mods/x.pw.toml", &metafile);
    project.write("pack/index.toml", &index);
    project.write("pack/pack.toml", &pack);
    project
}

async fn context_for(project: &ScratchProject, api: &str, key: Option<&str>) -> AppContext {
    let mut context = project.context().await;
    context.api_urls.curseforge = api.to_owned();
    context.credentials.curseforge_api_key = key.map(str::to_owned);
    context
}

fn code_of_cause(error: &Report) -> String {
    let mut diagnostic: &dyn Diagnostic = error.as_ref();
    while let Some(cause) = diagnostic.diagnostic_source() {
        diagnostic = cause;
    }
    diagnostic
        .code()
        .map(|code| code.to_string())
        .unwrap_or_default()
}

#[tokio::test]
async fn a_curseforge_mod_is_downloaded_with_the_api_key_and_then_locked() {
    let project = project_including_a_curseforge_mod();
    let api = fake_curseforge(true);
    let with_key = context_for(&project, &api, Some(KEY)).await;

    build_all_with(&project, &with_key, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    assert_eq!(project.read("out/mods/x.jar"), JAR);
    let without_key = context_for(&project, &api, None).await;
    build_all_with(&project, &without_key, LockfileReuse::Only)
        .await
        .expect("the lockfile already has the url");
}

#[tokio::test]
async fn a_curseforge_mod_without_a_key_says_so() {
    let project = project_including_a_curseforge_mod();
    let context = context_for(&project, &fake_curseforge(true), None).await;

    let error = build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect_err("there is no key");

    assert_eq!(code_of_cause(&error), "mcman::no_curseforge_key");
}

#[tokio::test]
async fn a_curseforge_mod_its_author_keeps_on_curseforge_says_so() {
    let project = project_including_a_curseforge_mod();
    let context = context_for(&project, &fake_curseforge(false), Some(KEY)).await;

    let error = build_all_with(&project, &context, LockfileReuse::Prefer)
        .await
        .expect_err("there is no url to download");

    assert_eq!(
        code_of_cause(&error),
        "mcman::curseforge_download_not_allowed"
    );
}
