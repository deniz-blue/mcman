use mcman_kdl::{KdlRead, KdlWrite};
use mcman_model::lockfile::Lockfile;

const WRITTEN_IN_ANY_ORDER: &str = r#"lock version=1
target server
target client
use modrinth sodium lock:dir=mods
use modrinth lithium lock:dir=mods lock:targets=server
include packwiz "https://example.invalid/pack.toml"
use github "owner/repo" lock:dir=mods
use modrinth lithium lock:dir=extra
"#;

const SORTED: &str = r#"lock version=1
target client
target server
use github "owner/repo" lock:dir=mods
use modrinth lithium lock:dir=extra
use modrinth lithium lock:dir=mods lock:targets=server
use modrinth sodium lock:dir=mods
include packwiz "https://example.invalid/pack.toml"
"#;

fn read(text: &str) -> Lockfile {
    Lockfile::parse_from_str("mcman.lock", text).expect("a lockfile")
}

#[test]
fn targets_are_written_by_name_and_entries_by_source_id_and_folder() {
    let written = read(WRITTEN_IN_ANY_ORDER).to_kdl_str();

    assert_eq!(written, SORTED);
    assert_eq!(read(&written).to_kdl_str(), written);
}

#[test]
fn a_lockfile_in_another_order_has_the_same_targets() {
    let held = read(WRITTEN_IN_ANY_ORDER);
    let fewer = read(&WRITTEN_IN_ANY_ORDER.replace("use modrinth lithium lock:dir=extra\n", ""));

    assert!(held.has_the_same_targets_as(&read(SORTED)));
    assert!(!held.has_the_same_targets_as(&fewer));
}
