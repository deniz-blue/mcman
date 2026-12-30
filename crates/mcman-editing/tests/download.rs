use mcman_edit::ReleaseFile;
use mcman_editing::download::download_release;
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};

fn release(url: String, file_name: &str, sha512: String) -> ReleaseFile {
    ReleaseFile {
        version_id: "1".into(),
        version_number: "1.0".into(),
        file_name: file_name.into(),
        url,
        sha512,
        sha1: String::new(),
        size: None,
    }
}

fn names_in(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();

    names
}

#[tokio::test]
async fn a_download_writes_the_one_file_and_never_replaces_one() {
    let server = FakeServer::start([("/a.jar", "PK the jar")]);
    let project = ScratchProject::new("");
    let ctx = project.context().await;
    let folder = tempfile::tempdir().unwrap();
    let sha512 = ChecksumAlgorithm::Sha512.digest(b"PK the jar");
    let wanted = release(format!("{}/a.jar", server.url), "a.jar", sha512);

    let saved = download_release(&ctx, &wanted, folder.path())
        .await
        .unwrap();

    assert_eq!(saved, folder.path().join("a.jar"));
    assert_eq!(std::fs::read(&saved).unwrap(), b"PK the jar");
    assert_eq!(names_in(folder.path()), ["a.jar"]);

    std::fs::write(&saved, "mine").unwrap();
    let again = download_release(&ctx, &wanted, folder.path()).await;
    assert!(again.unwrap_err().to_string().contains("already there"));
    assert_eq!(std::fs::read(&saved).unwrap(), b"mine");
}

#[tokio::test]
async fn what_is_not_the_file_is_not_written() {
    let server = FakeServer::start([("/page", "<html>"), ("/b.jar", "PK other")]);
    let project = ScratchProject::new("");
    let ctx = project.context().await;
    let folder = tempfile::tempdir().unwrap();
    let page = format!("{}/page", server.url);
    let jar = format!("{}/b.jar", server.url);
    let wrong_hash = ChecksumAlgorithm::Sha512.digest(b"something else");

    for wanted in [
        release(page, "a.jar", String::new()),
        release(jar.clone(), "b.jar", wrong_hash),
        release(jar.clone(), "../b.jar", String::new()),
        release(jar, "folder/b.jar", String::new()),
        release(String::new(), "c.jar", String::new()),
    ] {
        let refused = download_release(&ctx, &wanted, folder.path()).await;
        assert!(refused.is_err(), "{wanted:?}");
    }

    assert!(names_in(folder.path()).is_empty());
}
