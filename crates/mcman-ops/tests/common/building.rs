use mcman_ops::project::targets;
use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, selection::TargetSelection,
};
use mcman_test_support::scratch_project::ScratchProject;

pub async fn build_all(project: &ScratchProject, reuse: LockfileReuse) -> miette::Result<()> {
    build_all_with(project, &project.context().await, reuse).await
}

pub async fn build_all_with(
    scratch: &ScratchProject,
    context: &AppContext,
    reuse: LockfileReuse,
) -> miette::Result<()> {
    let project = Project::load(scratch.path("mcman.kdl"))
        .await
        .expect("the manifest loads");

    targets::build(
        context,
        &project,
        &TargetSelection::All,
        &reuse,
        &TaskReporter::open(),
    )
    .await
    .map(drop)
}
