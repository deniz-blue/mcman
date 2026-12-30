mod common;

use common::building::build_all;
use mcman_edit::{Edit, EntryId, InsertionPoint, NewAddon};
use mcman_editing::{
    open::open_pack,
    save::{plan_save, write_pack, LockProblem},
};
use mcman_io::relative_path::RelativePath;
use mcman_model::addons::{file::FileAddon, AddonSource};
use mcman_ops::{convert::pack_file::pack_at, project::targets};
use mcman_output::TaskReporter;
use mcman_resolve::{
    project::Project, reuse::LockfileReuse, selection::TargetSelection, update::update_lockfile,
};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use mcman_types::Side;

async fn build_named(project: &ScratchProject, names: &[&str]) -> miette::Result<()> {
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .expect("the manifest loads");
    let names = names.iter().map(|name| (*name).to_owned()).collect();

    targets::build(
        &project.context().await,
        &loaded,
        &TargetSelection::from_names(names),
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await
    .map(drop)
}

fn project_with_one_broken_target(server: &FakeServer) -> ScratchProject {
    ScratchProject::new(&format!(
        r#"
platform minecraft version="1.21.1"
group good {{
    use download "{url}/there.jar"
    target good path="./good"
}}
group broken {{
    use download "{url}/gone.jar"
    target broken path="./broken"
}}
"#,
        url = server.url
    ))
}

#[tokio::test]
async fn a_broken_entry_does_not_stop_a_target_that_does_not_have_it() {
    let server = FakeServer::start([("/there.jar", "there")]);
    let project = project_with_one_broken_target(&server);

    build_named(&project, &["good"])
        .await
        .expect("the good target builds");

    assert_eq!(project.read("good/there.jar"), "there");
    let lockfile = project.read("mcman.lock");
    assert!(!lockfile.contains("gone.jar"), "{lockfile}");
}

#[tokio::test]
async fn a_named_build_of_the_broken_target_fails() {
    let server = FakeServer::start([("/there.jar", "there")]);
    let project = project_with_one_broken_target(&server);

    let error = build_named(&project, &["broken"])
        .await
        .expect_err("its entry is gone");

    assert!(error.to_string().contains("gone.jar"), "{error}");
}

#[tokio::test]
async fn a_plain_build_builds_the_other_targets_and_then_fails() {
    let server = FakeServer::start([("/there.jar", "there")]);
    let project = project_with_one_broken_target(&server);

    let error = build_named(&project, &[])
        .await
        .expect_err("one entry is gone");

    assert!(error.to_string().contains("gone.jar"), "{error}");
    assert_eq!(project.read("good/there.jar"), "there");
    assert!(project.read("mcman.lock").contains("there.jar"));
}

#[tokio::test]
async fn every_broken_entry_is_listed() {
    let server = FakeServer::start([]);
    let project = ScratchProject::new(&format!(
        r#"
group one {{
    use download "{url}/first.jar"
    use download "{url}/second.jar"
    target one path="./one"
}}
group two {{
    use download "{url}/third.jar"
    target two path="./two"
}}
"#,
        url = server.url
    ));

    let report = build_named(&project, &[])
        .await
        .expect_err("nothing is served");

    let listed: Vec<String> = report
        .related()
        .expect("several errors")
        .map(ToString::to_string)
        .collect();
    assert_eq!(listed.len(), 3, "{listed:?}");
}

fn one_target_using(server: &FakeServer, files: &[&str]) -> String {
    let uses: String = files
        .iter()
        .map(|file| format!("use download \"{}/{file}\"\n", server.url))
        .collect();

    format!("{uses}target files path=\"./out\"\n")
}

#[tokio::test]
async fn an_update_keeps_the_old_lock_of_a_broken_entry_and_locks_the_rest() {
    let server = FakeServer::start([("/a.jar", "a"), ("/b.jar", "b"), ("/c.jar", "c")]);
    let project = ScratchProject::new(&one_target_using(&server, &["a.jar", "b.jar"]));
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the first build");
    server.stop_serving("/b.jar");
    project.write(
        "mcman.kdl",
        &one_target_using(&server, &["a.jar", "b.jar", "c.jar"]),
    );
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .expect("the manifest loads");

    let updated = update_lockfile(
        &project.context().await,
        &loaded,
        &LockfileReuse::Never,
        &TaskReporter::open(),
    )
    .await
    .expect("the lockfile is written");

    assert_eq!(updated.broken.targets(), ["files"]);
    let lockfile = project.read("mcman.lock");
    for file in ["a.jar", "b.jar", "c.jar"] {
        assert!(lockfile.contains(file), "{file} in {lockfile}");
    }
}

#[tokio::test]
async fn a_download_that_dies_after_it_was_locked_stops_only_its_target() {
    let server = FakeServer::start([("/there.jar", "there"), ("/gone.jar", "gone")]);
    let project = project_with_one_broken_target(&server);
    build_named(&project, &[]).await.expect("the first build");
    std::fs::remove_dir_all(project.path("store")).expect("an empty store");
    std::fs::remove_dir_all(project.path("good")).expect("an unbuilt target");
    server.stop_serving("/gone.jar");

    let error = build_named(&project, &[])
        .await
        .expect_err("the download is gone");

    assert!(error.to_string().contains("could not fetch"), "{error}");
    assert_eq!(project.read("good/there.jar"), "there");
    assert_eq!(project.read("broken/gone.jar"), "gone");
}

#[tokio::test]
async fn a_new_minecraft_version_keeps_the_whole_old_lock_of_a_broken_target() {
    let server = FakeServer::start([("/a.jar", "a"), ("/b.jar", "b")]);
    let project = ScratchProject::new(&format!(
        "platform minecraft version=\"1.21.1\"\n{}",
        one_target_using(&server, &["a.jar", "b.jar"])
    ));
    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the first build");
    let before = project.read("mcman.lock");
    server.stop_serving("/b.jar");
    std::fs::remove_dir_all(project.path("store")).expect("an empty store");
    project.write(
        "mcman.kdl",
        &format!(
            "platform minecraft version=\"1.21.4\"\n{}",
            one_target_using(&server, &["a.jar", "b.jar"])
        ),
    );

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect_err("one entry is gone");

    assert_eq!(project.read("mcman.lock"), before);
}

#[tokio::test]
async fn a_save_says_why_each_entry_is_not_locked_and_what_to_set() {
    let server = FakeServer::start([]);
    let project = ScratchProject::new(&format!(
        "platform minecraft version=\"1.21.1\"\nuse download \"{}/gone.jar\"\nuse curseforge jei\ntarget files path=\"./out\"\n",
        server.url
    ));
    project.write("there.txt", "there");
    let file = pack_at(&project.path("")).expect("a manifest");
    let mut open = open_pack(file.clone()).expect("the manifest opens");
    let added = NewAddon {
        title: "There".into(),
        source: AddonSource::File(FileAddon {
            from: "there.txt".into(),
            path: RelativePath::parse("there.txt").expect("a relative path"),
            url: None,
        }),
        side: None,
        folder: "",
        version: None,
        download: None,
    };
    open.document
        .apply(&Edit::Add {
            place: InsertionPoint::End,
            addon: Box::new(added),
        })
        .expect("the file is added");

    let plan = plan_save(&project.context().await, &file, open.document.as_ref())
        .await
        .expect("a plan");

    let Some(LockProblem::EntriesNotLocked(entries)) = plan.lock_problem else {
        panic!("two entries are broken");
    };
    let [download, curseforge] = entries.as_slice() else {
        panic!("{entries:?}");
    };
    assert_eq!(download.name, "gone.jar");
    assert_eq!(download.reason, "404 Not Found");
    assert_eq!(curseforge.name, "jei");
    let help = curseforge.help.as_deref().expect("what to set");
    assert!(help.contains("CURSEFORGE_API_KEY"), "{help}");
}

#[tokio::test]
async fn a_target_that_cannot_be_exported_or_installed_does_not_stop_the_others() {
    let project = ScratchProject::new(
        r#"
group pack {
    use file "./a.txt" meta:overwrite=#false
    target "pack" path="./pack" type=unsup
}
group taken {
    use file "./a.txt"
    target "taken" path="./taken"
}
group good {
    use file "./a.txt"
    target "good" path="./good"
}
"#,
    );
    project.write("a.txt", "a");
    project.write("taken", "a file where the folder goes");

    let error = build_named(&project, &[])
        .await
        .expect_err("two targets fail");

    assert_eq!(project.read("good/a.txt"), "a");
    let said: Vec<String> = error
        .related()
        .expect("both are listed")
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        said,
        ["could not export `pack`", "could not install `taken`"]
    );
}

#[tokio::test]
async fn saving_another_change_keeps_a_bad_repository_byte_for_byte() {
    let manifest = "platform minecraft version=\"1.21.1\"\ndir mods {\n\tuse   github \"my org/tool\"  asset=\"*.jar\" /* ours */ // too\n\tuse modrinth lithium\n}\ntarget files path=\"./out\"\n";
    let project = ScratchProject::new(manifest);
    let file = pack_at(&project.path("")).expect("a manifest");
    let mut open = open_pack(file.clone()).expect("the manifest opens");
    let problems: Vec<String> = open
        .document
        .manifest()
        .expect("a manifest")
        .problems()
        .into_iter()
        .map(|problem| problem.message)
        .collect();
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("my org/tool")),
        "{problems:?}"
    );
    open.document
        .apply(&Edit::SetSide {
            id: EntryId("1/1".to_owned()),
            side: Some(Side::Client),
        })
        .expect("the other entry changes");

    let plan = plan_save(&project.context().await, &file, open.document.as_ref())
        .await
        .expect("a plan");
    write_pack(&file, &plan.changes).await.expect("saved");

    assert_eq!(
        project.read("mcman.kdl"),
        manifest.replace(
            "use modrinth lithium",
            "use modrinth lithium meta:side=client"
        )
    );
    assert!(matches!(
        plan.lock_problem,
        Some(LockProblem::LockfileNotUpdated(_))
    ));
}
