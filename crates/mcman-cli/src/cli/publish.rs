use std::{
    io::{stdin, stdout, IsTerminal},
    path::Path,
};

use clap::Args;
use inquire::{Confirm, InquireError, Password};
use mcman_io::relative_path::RelativePath;
use mcman_ops::{
    package_cache::ObjectFile,
    project::{build, TargetSelection},
    publish::{Destination, PasswordPrompt, Server, Upload},
    resolve::LockfileReuse,
};
use mcman_output::{bytes, TaskReporter};
use miette::{bail, miette, IntoDiagnostic, Result};

use crate::cli::{manifest::load, open_context, stdout::print_stdout, ManifestArgs};

#[derive(Debug, Args)]
pub struct PublishArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// The target to build and upload
    pub target: String,
    /// Where it goes: ssh://user@host/folder, ssh://user@host/~/folder or ftp://user@host/folder
    pub destination: String,
    /// Upload without asking; files changed on the server are left as they are
    #[arg(long)]
    pub yes: bool,
    /// Show what would be uploaded, and stop
    #[arg(long)]
    pub dry_run: bool,
}

impl PublishArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let destination: Destination = self.destination.parse()?;
        let terminal = stdin().is_terminal() && stdout().is_terminal();
        if !(terminal || self.yes || self.dry_run) {
            bail!("publish asks before it uploads, and there is no terminal to ask in: add `--yes`, or `--dry-run` to only look");
        }
        let project = load(&self.manifest).await?;
        let ctx = open_context(store).await?;

        let selection = TargetSelection::Named(vec![self.target.clone()]);
        let built = build(
            &ctx,
            &project,
            &selection,
            &LockfileReuse::Prefer,
            &TaskReporter::open(),
        )
        .await?
        .pop()
        .ok_or_else(|| miette!("`{}` was not built", self.target))?;
        let ask_password = |question: &str| {
            Password::new(question)
                .without_confirmation()
                .prompt()
                .into_diagnostic()
        };
        let ask_password: Option<&PasswordPrompt> = match terminal {
            true => Some(&ask_password),
            false => None,
        };
        let server = Server::connect(destination, &ctx.credentials, ask_password).await?;
        let mut upload = server.compare(&ctx, built, &TaskReporter::open()).await?;
        print_stdout(&plan(&upload))?;

        let agreed = !self.dry_run && (self.yes || answered(&mut upload)?);
        if agreed && !upload.is_up_to_date()? {
            return upload.run(&ctx, &TaskReporter::open()).await;
        }
        upload.close().await;

        Ok(())
    }
}

fn answered(upload: &mut Upload) -> Result<bool> {
    for file in upload.changed_there.clone() {
        let question = format!("Replace {}, which was changed on the server?", file.path);
        match confirm(&question)? {
            Some(true) => upload.replace_changed_there(&file.path),
            Some(false) => {}
            None => return Ok(false),
        }
    }
    if upload.changes_no_files() {
        return Ok(true);
    }
    let question = format!(
        "Upload {} and remove {} on {}?",
        upload.new.len() + upload.changed.len(),
        upload.removed.len(),
        upload.destination()
    );

    Ok(confirm(&question)? == Some(true))
}

fn confirm(question: &str) -> Result<Option<bool>> {
    match Confirm::new(question).with_default(false).prompt() {
        Ok(answer) => Ok(Some(answer)),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => Ok(None),
        Err(error) => Err(error).into_diagnostic(),
    }
}

fn plan(upload: &Upload) -> String {
    let sized = |files: &[ObjectFile]| -> Vec<String> {
        files
            .iter()
            .map(|file| format!("{}  {}", file.path, bytes(file.object.size)))
            .collect()
    };
    let named =
        |paths: &[RelativePath]| -> Vec<String> { paths.iter().map(ToString::to_string).collect() };
    let sections = [
        ("new", sized(&upload.new)),
        ("changed", sized(&upload.changed)),
        ("removed", named(&upload.removed)),
        ("changed on the server", sized(&upload.changed_there)),
        ("left as they are", named(&upload.left_alone)),
    ];
    let listed: String = sections
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(title, mut lines)| {
            lines.sort();
            format!("{title}\n  {}\n", lines.join("\n  "))
        })
        .collect();

    let warning = match upload.is_unencrypted() {
        true => "This server offers no TLS: the password and the files go unencrypted.\n",
        false => "",
    };

    match listed.is_empty() {
        true => format!("{warning}{} is up to date.\n", upload.destination()),
        false => format!("{warning}To {}:\n\n{listed}", upload.destination()),
    }
}
