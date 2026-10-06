use mcman::{
    core::kdl::{KdlRead, KdlWrite},
    install::InstalledTargets,
};
use std::fs;

fn installed(fixture: &str) -> InstalledTargets {
    let path = format!("tests/fixtures/{fixture}.kdl");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    InstalledTargets::parse_from_str(&path, &text)
        .unwrap_or_else(|e| panic!("{path} should parse:\n{e:?}"))
}

#[test]
fn a_numeric_hash_survives_the_round_trip() {
    let mut installed = installed("installed");
    installed.targets[0].files[0].object.key =
        "1234567890123456789012345678901234567890123456789012345678901234"
            .parse()
            .unwrap();

    assert_eq!(
        InstalledTargets::parse_from_str("rewritten.kdl", &installed.to_kdl_str()).unwrap(),
        installed
    );
}
