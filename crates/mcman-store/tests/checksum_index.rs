use mcman_io::checksum::{ChecksumAlgorithm, Checksums};
use mcman_store::{Store, StoreError};
use tempfile::TempDir;
use tokio::io::AsyncWriteExt;

async fn store() -> (TempDir, Store) {
    let root = TempDir::new().expect("a temp dir");
    let store = Store::open(root.path()).await.expect("the store opens");
    (root, store)
}

#[tokio::test]
async fn clearing_a_store_that_was_never_made_is_done_already() {
    let root = TempDir::new().expect("a temp dir");
    let never_made = root.path().join("store");

    Store::clear(&never_made).await.expect("nothing to clear");

    assert!(!never_made.exists());
}

#[tokio::test]
async fn a_store_in_use_says_who_may_be_using_it() {
    let (root, _held) = store().await;

    let error = Store::clear(root.path()).await.expect_err("it is held");

    let help = miette::Diagnostic::help(&error).expect("help").to_string();
    assert!(help.contains("mcman edit"), "{help}");
}

#[tokio::test]
async fn an_object_written_against_a_checksum_is_found_by_it() {
    let (_root, store) = store().await;
    let sha256 = Checksums::of_bytes(ChecksumAlgorithm::Sha256, b"hello world");

    let writer = store.objects().write().expect("a writer");
    let mut object = writer.expect("config/hello.txt", &sha256);
    object.write_all(b"hello world").await.expect("writes");
    let stored = object.finish().await.expect("finishes");

    let found = store
        .objects()
        .find(&sha256)
        .await
        .expect("the index reads");
    assert_eq!(found, Some(stored));
}

#[tokio::test]
async fn a_weaker_checksum_the_writer_never_checked_finds_nothing() {
    let (_root, store) = store().await;
    let sha1_of_other_bytes = Checksums::of_bytes(ChecksumAlgorithm::Sha1, b"other bytes");
    let expected = sha1_of_other_bytes.clone().merge(Checksums::of_bytes(
        ChecksumAlgorithm::Sha256,
        b"hello world",
    ));

    let writer = store.objects().write().expect("a writer");
    let mut object = writer.expect("config/hello.txt", &expected);
    object.write_all(b"hello world").await.expect("writes");
    object.finish().await.expect("finishes");

    let found = store
        .objects()
        .find(&sha1_of_other_bytes)
        .await
        .expect("the index reads");
    assert_eq!(found, None);
}

#[tokio::test]
async fn bytes_that_fail_their_checksum_are_not_found_by_it() {
    let (_root, store) = store().await;
    let sha256 = Checksums::of_bytes(ChecksumAlgorithm::Sha256, b"hello world");

    let writer = store.objects().write().expect("a writer");
    let mut object = writer.expect("config/hello.txt", &sha256);
    object.write_all(b"other bytes").await.expect("writes");
    let refused = object
        .finish()
        .await
        .expect_err("a mismatch should be refused");
    assert!(matches!(refused, StoreError::Checksum(_)));

    let found = store
        .objects()
        .find(&sha256)
        .await
        .expect("the index reads");
    assert_eq!(found, None);
}
