#![allow(dead_code)]

pub mod fake_server;
#[cfg(unix)]
pub mod ftp;
pub mod recording_server;

use std::{path::Path, sync::Arc};

use mcman_ops::project::build::build;
use mcman_output::TaskReporter;
use mcman_resolve::{
    context::AppContext, project::Project, reuse::LockfileReuse, selection::TargetSelection,
};
use mcman_store::Store;
use miette::{Diagnostic, Report};
use tempfile::TempDir;

pub fn error_code(report: &Report) -> String {
    deepest(report, |diagnostic| {
        diagnostic.code().map(|code| code.to_string())
    })
}

pub fn help_of(report: &Report) -> String {
    deepest(report, |diagnostic| {
        diagnostic.help().map(|help| help.to_string())
    })
}

fn deepest(report: &Report, of: impl Fn(&dyn Diagnostic) -> Option<String>) -> String {
    let mut diagnostic: Option<&dyn Diagnostic> = Some(report.as_ref());
    let mut found = String::new();

    while let Some(current) = diagnostic {
        found = of(current).unwrap_or(found);
        diagnostic = current.diagnostic_source();
    }

    found
}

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
        self.build_with(&self.context().await, reuse).await
    }

    pub async fn context(&self) -> AppContext {
        let store = Store::open(self.path("store"))
            .await
            .expect("the store opens");
        AppContext::new(Arc::new(store))
    }

    pub async fn build_with(
        &self,
        context: &AppContext,
        reuse: LockfileReuse,
    ) -> miette::Result<()> {
        let project = Project::load(self.path("mcman.kdl"))
            .await
            .expect("the manifest loads");

        build(
            context,
            &project,
            &TargetSelection::All,
            &reuse,
            &TaskReporter::open(),
        )
        .await
        .map(drop)
    }
}
