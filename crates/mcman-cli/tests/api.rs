mod common;

use std::path::Path;

use common::mcman;

fn refused(arguments: &[&str]) -> String {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = mcman(here, |command| {
        command.arg("api").args(arguments);
    });

    assert!(!output.status.success());
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn curseforge_without_an_api_key_says_what_to_set() {
    let error = refused(&["curseforge", "project", "jei"]);

    assert!(error.contains("mcman::no_curseforge_key"), "{error}");
    assert!(error.contains("CURSEFORGE_API_KEY"), "{error}");
}

#[test]
fn a_github_repository_needs_its_owner() {
    let error = refused(&["github", "releases", "essentials"]);

    assert!(error.contains("mcman::not_a_repository"), "{error}");
}
