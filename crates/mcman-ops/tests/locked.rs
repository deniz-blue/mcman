mod common;

use common::building::build_all;
use mcman_resolve::reuse::LockfileReuse;
use mcman_test_support::scratch_project::ScratchProject;

async fn built_with_a_local_folder() -> ScratchProject {
    let project = ScratchProject::new(
        r#"
dir config {
    use folder "./config" meta:overwrite=#true
}
target "files" path="./out"
"#,
    );
    project.write("config/a.toml", "a = 1");
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the first build");
    project
}

#[tokio::test]
async fn a_locked_build_accepts_local_files_that_have_not_changed() {
    let project = built_with_a_local_folder().await;

    build_all(&project, LockfileReuse::Only)
        .await
        .expect("nothing changed");
}

#[tokio::test]
async fn a_locked_build_refuses_an_edited_local_file() {
    let project = built_with_a_local_folder().await;
    project.write("config/a.toml", "a = 2");

    let error = build_all(&project, LockfileReuse::Only)
        .await
        .expect_err("the lockfile pins the old contents");

    assert!(
        error.to_string().contains("does not match the lockfile"),
        "{error}"
    );
    assert_eq!(project.read("out/config/a.toml"), "a = 1");
}

#[tokio::test]
async fn a_locked_build_refuses_a_new_file_in_a_local_folder() {
    let project = built_with_a_local_folder().await;
    project.write("config/b.toml", "b = 1");

    let error = build_all(&project, LockfileReuse::Only)
        .await
        .expect_err("the lockfile does not list the new file");

    assert!(
        error.to_string().contains("does not match the lockfile"),
        "{error}"
    );
}

async fn built_with_local_files_in_a_package() -> ScratchProject {
    let project = ScratchProject::new(
        r#"
package settings {
    use folder "./config"
    use file "./motd.txt"
}
target "files" path="./out"
"#,
    );
    project.write("config/a.toml", "a = 1");
    project.write("motd.txt", "hello");
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the first build");
    project
}

#[tokio::test]
async fn an_edited_file_inside_a_package_reaches_the_next_build() {
    let project = built_with_local_files_in_a_package().await;
    project.write("motd.txt", "changed");

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the second build");

    assert_eq!(project.read("out/motd.txt"), "changed");
    assert_eq!(project.read("out/a.toml"), "a = 1");
}

#[tokio::test]
async fn a_locked_build_checks_the_files_inside_a_package() {
    let project = built_with_local_files_in_a_package().await;
    build_all(&project, LockfileReuse::Only)
        .await
        .expect("nothing changed");
    project.write("config/b.toml", "b = 1");

    let error = build_all(&project, LockfileReuse::Only)
        .await
        .expect_err("the lockfile does not list the new file");

    assert!(
        error.to_string().contains("does not match the lockfile"),
        "{error}"
    );
}

#[tokio::test]
async fn a_locked_build_lists_every_mismatch() {
    let project = ScratchProject::new(
        r#"
use file "./a.txt"
use file "./b.txt"
use file "./c.txt"
target "files" path="./out"
"#,
    );
    for name in ["a.txt", "b.txt", "c.txt"] {
        project.write(name, "old");
    }
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the first build");
    let locked = project.read("mcman.lock");

    project.write("a.txt", "new");
    project.write("b.txt", "new");
    project.write(
        "mcman.kdl",
        r#"
use file "./a.txt"
use file "./b.txt"
use download "https://example.invalid/d.jar"
target "files" path="./out"
"#,
    );

    let error = build_all(&project, LockfileReuse::Only)
        .await
        .expect_err("four things differ");

    let said = error.to_string();
    for line in [
        "- `use file a.txt`",
        "- `use file b.txt`",
        "- `use download \"https://example.invalid/d.jar\"`",
        "- `use file c.txt` is locked, and no longer in the manifest",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert_eq!(project.read("mcman.lock"), locked);
}

const TWO_LOCAL_FILES: &str = r#"
use file "./a.txt"
use file "./b.txt"
target "files" path="./out"
"#;

async fn built_with_two_local_files() -> ScratchProject {
    let project = ScratchProject::new(TWO_LOCAL_FILES);
    project.write("a.txt", "a");
    project.write("b.txt", "b");
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the first build");
    project
}

#[tokio::test]
async fn moving_a_line_in_the_manifest_leaves_the_lockfile_alone() {
    let project = built_with_two_local_files().await;
    let locked = project.read("mcman.lock");

    project.write(
        "mcman.kdl",
        r#"
use file "./b.txt"
use file "./a.txt"
target "files" path="./out"
"#,
    );
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the second build");

    assert_eq!(project.read("mcman.lock"), locked);
}

#[tokio::test]
async fn a_lockfile_that_differs_only_in_order_is_not_rewritten() {
    let project = built_with_two_local_files().await;
    let sorted = project.read("mcman.lock");
    let at = |name: &str| sorted.find(name).expect("locked");
    let (first, second) = (at("use file a.txt"), at("use file b.txt"));
    let swapped = format!(
        "{}{}{}",
        &sorted[..first],
        &sorted[second..],
        &sorted[first..second]
    );
    project.write("mcman.lock", &swapped);

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the second build");

    assert_eq!(project.read("mcman.lock"), swapped);
}

#[tokio::test]
async fn a_locked_build_accepts_lines_and_targets_in_another_order() {
    let project = built_with_two_local_files().await;
    project.write(
        "mcman.kdl",
        &format!("{TWO_LOCAL_FILES}target \"also\" path=\"./also\"\n"),
    );
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("both targets are locked");

    project.write(
        "mcman.kdl",
        r#"
use file "./b.txt"
use file "./a.txt"
target "also" path="./also"
target "files" path="./out"
"#,
    );

    build_all(&project, LockfileReuse::Only)
        .await
        .expect("the same things are locked");
}

#[tokio::test]
async fn output_that_is_not_utf_8_does_not_fail_a_build() {
    let project = ScratchProject::new(
        r#"
package made {
    use file "./noise.sh"
    build {
        execute "sh noise.sh"
    }
    select "made.txt"
}
target "files" path="./out"
"#,
    );
    project.write("noise.sh", "printf '\\377\\n'\necho made > made.txt\n");

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the build");

    assert_eq!(project.read("out/made.txt"), "made\n");
}
