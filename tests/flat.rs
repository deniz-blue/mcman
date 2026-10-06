use mcman::{
    core::kdl::KdlRead,
    flat::{self, FlatManifest, FlattenWarning},
    manifest::Manifest,
    platform::Platform,
};
use miette::Diagnostic;
use std::fs;

fn manifest(fixture: &str) -> Manifest {
    let path = format!("tests/fixtures/{fixture}.kdl");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    Manifest::parse_from_str(&path, &text).unwrap_or_else(|e| panic!("{path} should parse:\n{e:?}"))
}

fn flatten(fixture: &str) -> FlatManifest {
    flat::from_manifest(&manifest(fixture))
        .unwrap_or_else(|e| panic!("{fixture} should flatten:\n{e:?}"))
}

fn addons(flat: &FlatManifest, target: &str, directory: &str) -> Vec<String> {
    flat.targets
        .iter()
        .find(|candidate| candidate.target.name == target)
        .unwrap_or_else(|| panic!("no target `{target}`"))
        .scope
        .directories
        .iter()
        .find(|candidate| candidate.path.to_string() == directory)
        .map(|found| found.addons.iter().map(|addon| addon.to_string()).collect())
        .unwrap_or_default()
}

fn platforms(flat: &FlatManifest, target: &str) -> Vec<Platform> {
    flat.targets
        .iter()
        .find(|candidate| candidate.target.name == target)
        .unwrap_or_else(|| panic!("no target `{target}`"))
        .scope
        .platforms
        .iter()
        .map(|platform| platform.value.clone())
        .collect()
}

fn rejection(fixture: &str) -> String {
    flat::from_manifest(&manifest(fixture))
        .expect_err(&format!("{fixture} should be rejected"))
        .to_string()
}

fn labelled_source(fixture: &str) -> String {
    let error = flat::from_manifest(&manifest(fixture))
        .expect_err(&format!("{fixture} should be rejected"));
    let label = error
        .labels()
        .unwrap_or_else(|| panic!("{fixture} error carries no label"))
        .next()
        .unwrap_or_else(|| panic!("{fixture} error carries no label"));

    let text = fs::read_to_string(format!("tests/fixtures/{fixture}.kdl")).unwrap();
    text[label.offset()..label.offset() + label.len()].to_string()
}

#[test]
fn inheritance() {
    insta::assert_debug_snapshot!(flatten("inheritance"));
}

#[test]
fn full_design_doc() {
    insta::assert_debug_snapshot!(flatten("full-mcman"));
}

#[test]
fn an_ancestor_reaches_targets_in_subgroups() {
    let flat = flatten("inheritance");

    assert!(addons(&flat, "lobby", "plugins")
        .iter()
        .any(|addon| addon.starts_with("modrinth luckperms")));
    assert!(addons(&flat, "smp", "plugins")
        .iter()
        .any(|addon| addon.starts_with("modrinth luckperms")));
    assert!(addons(&flat, "smp", "plugins")
        .iter()
        .any(|addon| addon.starts_with("modrinth spark")));
}

#[test]
fn siblings_are_invisible_to_each_other() {
    let flat = flatten("inheritance");
    let smp = addons(&flat, "smp", "plugins");

    assert!(
        !smp.iter()
            .any(|preset| preset.contains("fastasyncworldedit")),
        "smp picked up lobby's plugin: {smp:?}"
    );
}

#[test]
fn inherited_declarations_come_before_local_ones() {
    let flat = flatten("inheritance");

    assert_eq!(
        addons(&flat, "lobby", "plugins"),
        [
            "modrinth luckperms version=\"5.4.0\"",
            "modrinth spark version=\"1.10\"",
            "modrinth fastasyncworldedit version=latest",
        ]
    );
}

#[test]
fn two_declarations_writing_one_file_are_rejected() {
    let error = rejection("conflicting-file");

    assert!(
        error.contains("plugins/config.yml"),
        "unexpected error: {error}"
    );
}

#[test]
fn one_file_name_in_two_dirs_is_two_files() {
    let files = flatten("dir-scoped-files");
    let directories = &files.targets[0].scope.directories;

    assert_eq!(directories.len(), 2);
    for directory in directories {
        assert_eq!(directory.copies.len(), 1);
        assert_eq!(directory.copies[0].to.to_string(), "config.yml");
    }
}

#[test]
fn two_dirs_composing_to_one_path_are_rejected() {
    let error = rejection("conflicting-file-across-dirs");

    assert!(
        error.contains("plugins/LuckPerms/config.yml"),
        "unexpected error: {error}"
    );
}

#[test]
fn a_group_reaching_no_target_warns() {
    assert_eq!(
        flatten("inheritance").warnings,
        [FlattenWarning::GroupWithoutTarget {
            label: Some("unreachable".into())
        }]
    );
}

#[test]
fn a_platform_reaches_targets_in_subgroups() {
    let flat = flatten("platform");

    assert!(matches!(
        platforms(&flat, "proxy").as_slice(),
        [Platform::Velocity(_)]
    ));
    assert_eq!(platforms(&flat, "plain"), []);

    let smp = platforms(&flat, "smp");
    let [Platform::Minecraft(minecraft), Platform::Fabric(fabric)] = smp.as_slice() else {
        panic!("`smp` should inherit the minecraft and fabric platforms of its parent group");
    };
    assert_eq!(minecraft.version.as_deref(), Some("1.21.1"));
    assert_eq!(fabric.loader.as_deref(), Some("0.16.5"));
}

#[test]
fn a_platform_without_the_one_it_needs_is_rejected() {
    assert_eq!(
        rejection("missing-minecraft"),
        "platform `fabric` needs a `minecraft` platform"
    );
}

#[test]
fn a_redeclared_platform_is_rejected() {
    assert_eq!(
        rejection("redeclared-platform"),
        "a second platform `fabric` is declared in group `smp`"
    );
}

#[test]
fn a_redeclared_platform_points_at_both_declarations() {
    let error = flat::from_manifest(&manifest("redeclared-platform"))
        .expect_err("redeclared-platform should be rejected");
    let text = fs::read_to_string("tests/fixtures/redeclared-platform.kdl").unwrap();
    let sources: Vec<String> = error
        .labels()
        .expect("the error carries labels")
        .map(|label| text[label.offset()..label.offset() + label.len()].to_string())
        .collect();

    assert_eq!(
        sources,
        [
            "platform fabric loader=\"0.15.0\"",
            "platform fabric loader=\"0.16.5\"",
        ]
    );
}

#[test]
fn a_repeated_target_name_is_rejected() {
    let error = rejection("duplicate-target");

    assert!(error.contains("`lobby`"), "unexpected error: {error}");
}

#[test]
fn a_redeclared_package_is_rejected() {
    let error = rejection("redeclared-package");

    assert!(
        error.contains("package `customplugin` is declared again in group `lobby`"),
        "unexpected error: {error}"
    );
}

#[test]
fn every_rejection_points_at_the_offending_declaration() {
    assert!(labelled_source("redeclared-package").contains("fork.git"));
    assert!(labelled_source("conflicting-file").contains("config/lobby.yml"));
    assert!(labelled_source("duplicate-target").contains("./run/elsewhere"));
}
