use std::{
    io::{stdin, stdout, IsTerminal},
    path::{Path, PathBuf},
};

use clap::{
    builder::{PossibleValuesParser, TypedValueParser},
    Args,
};
use inquire::{Confirm, InquireError, Password};
use mcman_io::relative_path::RelativePath;
use mcman_model::{
    addons::{channel::Channel, AddonSource},
    lockfile::lockfile_path,
    manifest::TargetMeta,
};
use mcman_ops::{
    diff::revision::LockfileVersion,
    project::targets::{self, BuiltTarget},
};
use mcman_output::{bytes, TaskReporter};
use mcman_publish::{
    certificate::CertificateFingerprint,
    changelog::{markdown_between, previous_release, PreviousRelease},
    destination::{Destination, ReleasePage, ServerDestination},
    release::PendingRelease,
    upload::{PasswordPrompt, RemoteServer, Upload},
};
use mcman_resolve::{
    context::AppContext,
    identified::{AddonDownload, IdentifiedFiles},
    package_cache::object_file::ObjectFile,
    project::Project,
    reuse::LockfileReuse,
    selection::TargetSelection,
};
use miette::{bail, miette, IntoDiagnostic, Result, WrapErr};

use crate::{
    cli::{manifest::load, open_context, stdout::print_stdout, ManifestArgs},
    config::Config,
};

#[derive(Debug, Args)]
pub struct PublishArgs {
    #[command(flatten)]
    pub manifest: ManifestArgs,
    /// The target to build and upload
    pub target: String,
    /// Where it goes: ssh://user@host/folder, ssh://user@host/~/folder, ftp://user@host/folder, modrinth:project, curseforge:123456 or github:owner/repository
    pub destination: String,
    /// Upload without asking; files changed on a server are left as they are
    #[arg(long)]
    pub yes: bool,
    /// Show what would be uploaded, and stop
    #[arg(long)]
    pub dry_run: bool,
    /// Trust the one FTP server certificate with this SHA-256 fingerprint, such as a self-signed one [env: FTP_CERTIFICATE_SHA256]
    #[arg(long, value_name = "FINGERPRINT")]
    pub certificate_sha256: Option<CertificateFingerprint>,
    /// Changelog of a modpack release [default: what changed since the previous git tag]
    #[arg(long, value_name = "FILE")]
    pub changelog: Option<PathBuf>,
    /// Kind of modpack release [default: release]
    #[arg(
        long,
        value_parser = PossibleValuesParser::new(Channel::ALL.map(Channel::name))
            .try_map(|name| name.parse::<Channel>())
    )]
    pub channel: Option<Channel>,
}

struct Changelog {
    heading: String,
    text: String,
}

impl PublishArgs {
    pub async fn run(self, store: Option<&Path>) -> Result<()> {
        let mut destination: Destination = self.destination.parse()?;
        let terminal = stdin().is_terminal() && stdout().is_terminal();
        if !(terminal || self.yes || self.dry_run) {
            bail!("publish asks before it uploads, and there is no terminal to ask in: add `--yes`, or `--dry-run` to only look");
        }
        let for_releases_only = self.channel.is_some() || self.changelog.is_some();
        if for_releases_only && matches!(destination, Destination::Server(_)) {
            bail!("`--channel` and `--changelog` are for modpack releases, not for a server");
        }
        match &mut destination {
            Destination::Server(ServerDestination::Ftp(ftp)) => {
                ftp.pinned_certificate = match &self.certificate_sha256 {
                    Some(given) => Some(given.clone()),
                    None => Config::load()?.ftp_certificate_sha256,
                };
            }
            Destination::Server(ServerDestination::Ssh(_)) | Destination::Release(_) => {
                if self.certificate_sha256.is_some() {
                    bail!("`--certificate-sha256` is for an FTP server");
                }
            }
        }
        let project = load(&self.manifest).await?;
        let ctx = open_context(store).await?;

        match destination {
            Destination::Server(server) => self.upload(&ctx, &project, server, terminal).await,
            Destination::Release(page) => self.release(&ctx, &project, page).await,
        }
    }

    async fn built(&self, ctx: &AppContext, project: &Project) -> Result<BuiltTarget> {
        targets::build(
            ctx,
            project,
            &self.selection(),
            &LockfileReuse::Prefer,
            &TaskReporter::open(),
        )
        .await?
        .pop()
        .ok_or_else(|| miette!("`{}` was not built", self.target))
    }

    fn selection(&self) -> TargetSelection {
        TargetSelection::Named(vec![self.target.clone()])
    }

    async fn upload(
        &self,
        ctx: &AppContext,
        project: &Project,
        destination: ServerDestination,
        terminal: bool,
    ) -> Result<()> {
        let built = self.built(ctx, project).await?;
        let ask_password = |question: &str| {
            Password::new(question)
                .without_confirmation()
                .prompt()
                .into_diagnostic()
        };
        let ask_password: Option<&PasswordPrompt> =
            if terminal { Some(&ask_password) } else { None };
        let server = RemoteServer::connect(destination, &ctx.credentials, ask_password).await?;
        let mut upload = server.compare(ctx, built, &TaskReporter::open()).await?;
        print_stdout(&plan(&upload))?;

        let agreed = !self.dry_run && (self.yes || answered(&mut upload)?);
        if agreed && !upload.is_up_to_date()? {
            return upload.run(ctx, &TaskReporter::open()).await;
        }
        upload.close().await;

        Ok(())
    }

    async fn release(&self, ctx: &AppContext, project: &Project, page: ReleasePage) -> Result<()> {
        for flat in self.selection().select(&project.flat)? {
            page.check_accepts(&self.target, flat.target.kind)?;
        }
        if !self.dry_run {
            page.require_token(&ctx.credentials)?;
        }
        let built = self.built(ctx, project).await?;
        let version = built.meta.get("version").cloned().unwrap_or_default();
        let changelog = self
            .changelog(ctx, &project.manifest_path, &built.meta)
            .await?;
        let channel = self.channel.unwrap_or_default();
        let pending =
            PendingRelease::prepare(ctx, page, built, channel, changelog.text.clone()).await?;
        print_stdout(&release_plan(&pending, &changelog))?;
        if self.dry_run {
            return Ok(());
        }
        let question = format!("Publish {version} to {}?", pending.page);
        if !(self.yes || confirm(&question)? == Some(true)) {
            return Ok(());
        }
        let address = pending.publish(&TaskReporter::open()).await?;

        print_stdout(&format!("{address}\n"))
    }

    async fn changelog(
        &self,
        ctx: &AppContext,
        manifest: &Path,
        meta: &TargetMeta,
    ) -> Result<Changelog> {
        if let Some(file) = &self.changelog {
            let text = tokio::fs::read_to_string(file)
                .await
                .into_diagnostic()
                .wrap_err_with(|| format!("could not read `{}`", file.display()))?;

            return Ok(Changelog {
                heading: format!("Changelog from `{}`:", file.display()),
                text,
            });
        }
        let version = meta.get("version").map_or("", String::as_str);
        let (tag, before) = match previous_release(manifest, &self.target, version).await? {
            PreviousRelease::Tagged { tag, lockfile } => (tag, lockfile),
            PreviousRelease::NotFound { reason } => {
                return Ok(Changelog {
                    heading: format!("No changelog: {reason}."),
                    text: String::new(),
                });
            }
        };
        let after = LockfileVersion::File(lockfile_path(manifest))
            .read()
            .await?;

        let can_ask_curseforge = ctx.curseforge().is_some();
        let listed: Vec<AddonDownload> = [&before, &after]
            .into_iter()
            .flat_map(|lockfile| &lockfile.targets)
            .flat_map(AddonDownload::all_in)
            .filter(|listed| {
                can_ask_curseforge || !matches!(listed.addon, AddonSource::CurseForge(_))
            })
            .collect();
        let identified = IdentifiedFiles::find(ctx, &listed).await?;

        Ok(Changelog {
            heading: format!("Changelog since `{tag}`:"),
            text: markdown_between(&before, &after, &identified, meta),
        })
    }
}

fn release_plan(pending: &PendingRelease, changelog: &Changelog) -> String {
    let release = &pending.release;
    let note = pending
        .note()
        .map(|note| format!("{note}\n"))
        .unwrap_or_default();
    let mut plan = format!(
        "To {}:\n\n{} {}, {}\n  {}  {}\n{note}",
        pending.page,
        release.pack_name,
        release.version,
        release.channel,
        release.file_name,
        bytes(release.size),
    );
    if pending.writes_changelog() {
        plan.push('\n');
        plan.push_str(&changelog.heading);
        plan.push('\n');
        if !changelog.text.is_empty() {
            plan.push('\n');
            plan.push_str(changelog.text.trim_end());
            plan.push('\n');
        }
    }

    plan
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

    let warning = if upload.is_unencrypted() {
        "This server offers no TLS: the password and the files go unencrypted.\n"
    } else {
        ""
    };

    if listed.is_empty() {
        format!("{warning}{} is up to date.\n", upload.destination())
    } else {
        format!("{warning}To {}:\n\n{listed}", upload.destination())
    }
}

#[cfg(test)]
#[path = "../../../mcman-publish/tests/common/recording_server.rs"]
#[allow(dead_code)]
mod recording_server;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mcman_store::Store;
    use tempfile::TempDir;

    use super::{recording_server::RecordingServer, *};

    const PROJECT: &str = r#"{"id":"AAAA","slug":"neko","title":"Neko","description":"","client_side":"required","server_side":"optional","game_versions":[],"loaders":[],"versions":[]}"#;

    async fn published(folder: &Path, server: &RecordingServer, dry_run: bool) {
        let args = PublishArgs {
            manifest: ManifestArgs {
                manifest: Some(folder.join("mcman.kdl")),
            },
            target: "pack".to_owned(),
            destination: "modrinth:neko".to_owned(),
            yes: true,
            dry_run,
            certificate_sha256: None,
            changelog: None,
            channel: None,
        };
        let project = load(&args.manifest).await.expect("loads");
        let store = Store::open(folder.join("store")).await.expect("opens");
        let mut ctx = AppContext::new(Arc::new(store));
        ctx.api_urls.modrinth = server.url.clone();
        ctx.credentials.modrinth_token = Some("mrp_not_a_real_token".to_owned());
        let page = ReleasePage::Modrinth {
            project: "neko".to_owned(),
        };

        args.release(&ctx, &project, page).await.expect("publishes");
    }

    fn git(folder: &Path, arguments: &[&str]) {
        let status = std::process::Command::new("git")
            .current_dir(folder)
            .args(["-c", "user.name=test", "-c", "user.email=test@localhost"])
            .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
            .args(arguments)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {arguments:?}");
    }

    #[tokio::test]
    async fn a_dry_run_sends_nothing_and_a_release_carries_what_changed_since_the_tag() {
        let folder = TempDir::new().expect("a temp dir");
        let write = |name: &str, contents: &str| {
            std::fs::write(folder.path().join(name), contents).expect("writes the file");
        };
        let manifest = |version: &str, files: &str| {
            format!("platform minecraft version=\"1.21.1\"\nmeta name=\"Neko\" version=\"{version}\"\n{files}target pack path=\"./out\" type=mrpack\n")
        };
        let server = RecordingServer::start(|line| match line {
            "GET /v2/project/neko" => (200, PROJECT.to_owned()),
            "GET /v2/project/AAAA/version" => (200, "[]".to_owned()),
            "POST /v2/version" => (200, r#"{"id":"VVVV"}"#.to_owned()),
            _ => (404, String::new()),
        });
        write("options.txt", "fov:90");
        write("extra.toml", "on = true");
        write(
            "mcman.kdl",
            &manifest("1.0.0", "use file \"./options.txt\"\n"),
        );
        git(folder.path(), &["init", "-q"]);
        published(folder.path(), &server, true).await;
        git(folder.path(), &["add", "mcman.kdl", "mcman.lock"]);
        git(folder.path(), &["commit", "-qm", "one"]);
        git(folder.path(), &["tag", "v1.0.0"]);
        write(
            "mcman.kdl",
            &manifest(
                "1.1.0",
                "use file \"./options.txt\"\nuse file \"./extra.toml\"\n",
            ),
        );

        published(folder.path(), &server, true).await;
        let after_dry_runs = server.lines();
        published(folder.path(), &server, false).await;

        assert!(
            !after_dry_runs.iter().any(|line| line.starts_with("POST")),
            "{after_dry_runs:?}"
        );
        let upload = server
            .requests()
            .into_iter()
            .find(|received| received.line == "POST /v2/version")
            .expect("an upload")
            .text();
        assert!(upload.contains("## Neko 1.1.0"), "{upload}");
        assert!(upload.contains("added `extra.toml`"), "{upload}");
        assert!(upload.contains(r#""version_type":"release""#), "{upload}");
        assert!(upload.contains(r#""loaders":["minecraft"]"#), "{upload}");
    }
}
