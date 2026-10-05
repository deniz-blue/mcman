use mcman::{
    core::kdl::{KdlRead, KdlWrite},
    lockfile::Lockfile,
};
use std::fs;

fn lockfile(fixture: &str) -> Lockfile {
    let path = format!("tests/fixtures/{fixture}.kdl");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    Lockfile::parse_from_str(&path, &text).unwrap_or_else(|e| panic!("{path} should parse:\n{e:?}"))
}

#[test]
fn writing_and_reparsing_returns_the_same_lockfile() {
    let lock = lockfile("lock-full");

    assert_eq!(
        Lockfile::parse_from_str("rewritten.kdl", &lock.to_kdl_str()).unwrap(),
        lock
    );
}

#[test]
fn a_written_lockfile_reads_like_the_design_doc() {
    insta::assert_snapshot!(lockfile("lock-full").to_kdl_str());
}

#[test]
fn a_numeric_hash_survives_the_round_trip() {
    let mut lock = lockfile("lock-full");
    lock.placed[0].files[0].object.key =
        "1234567890123456789012345678901234567890123456789012345678901234"
            .parse()
            .unwrap();
    lock.targets[0].name = "12345".into();

    assert_eq!(
        Lockfile::parse_from_str("rewritten.kdl", &lock.to_kdl_str()).unwrap(),
        lock
    );
}
