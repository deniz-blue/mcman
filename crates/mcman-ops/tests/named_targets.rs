mod common;

use common::{fake_server::FakeServer, ScratchProject};
use mcman_ops::{
    project::{build, Project, TargetSelection},
    resolve::LockfileReuse,
};
use mcman_output::TaskReporter;

async fn build_named(project: &ScratchProject, names: &[&str]) -> miette::Result<()> {
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .expect("the manifest loads");
    let names = names.iter().map(|name| (*name).to_owned()).collect();

    build(
        &project.context().await,
        &loaded,
        &TargetSelection::from_names(names),
        &LockfileReuse::Prefer,
        &TaskReporter::open(),
    )
    .await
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
async fn a_broken_entry_still_stops_its_own_target_and_a_build_of_everything() {
    let server = FakeServer::start([("/there.jar", "there")]);
    let project = project_with_one_broken_target(&server);

    assert!(build_named(&project, &["broken"]).await.is_err());
    assert!(build_named(&project, &[]).await.is_err());
}
