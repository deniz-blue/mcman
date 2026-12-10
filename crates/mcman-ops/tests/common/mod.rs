#![allow(dead_code)]

use std::{path::Path, sync::Arc};

use mcman_ops::{
    context::AppContext,
    project::{build, Project, TargetSelection},
    resolve::LockfileReuse,
};
use mcman_output::TaskReporter;
use mcman_store::Store;
use tempfile::TempDir;

pub struct ScratchProject {
    root: TempDir,
}

impl ScratchProject {
    pub fn new(manifest: &str) -> Self {
        let project = Self {
            root: TempDir::new().expect("a temp dir"),
        };
        project.write("mcman.kdl", manifest);
        project
    }

    pub fn path(&self, relative: &str) -> std::path::PathBuf {
        self.root.path().join(relative)
    }

    pub fn write(&self, relative: &str, contents: &str) {
        let path = self.path(relative);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).expect("a directory");
        std::fs::write(path, contents).expect("writes the file");
    }

    pub fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.path(relative)).expect("reads the file")
    }

    pub async fn build(&self, reuse: LockfileReuse) -> miette::Result<()> {
        let store = Store::open(self.path("store"))
            .await
            .expect("the store opens");
        let context = AppContext::new(Arc::new(store));
        let project = Project::load(self.path("mcman.kdl"))
            .await
            .expect("the manifest loads");

        build(
            &context,
            &project,
            &TargetSelection::All,
            &reuse,
            &TaskReporter::open(),
        )
        .await
    }
}
