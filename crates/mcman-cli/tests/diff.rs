mod common;

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    process::Command,
};

use common::mcman;
use tempfile::TempDir;

fn sha1(of: &str) -> String {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);

    format!("{:040x}", hasher.finish())
}

fn lockfile(targets: &[&str], entries: &[String]) -> String {
    let targets: String = targets
        .iter()
        .map(|target| {
            let (name, rest) = target.split_once(' ').unwrap_or((target, ""));
            let (kind, platforms) = rest.split_once(' ').unwrap_or((rest, ""));
            let kind = match kind {
                "" | "files" => String::new(),
                kind => format!(" type={kind}"),
            };
            let platforms: String = platforms
                .split(' ')
                .filter(|platform| !platform.is_empty())
                .map(|platform| match platform.split_once('=') {
                    Some(("minecraft", version)) => {
                        format!("    platform minecraft version=\"{version}\"\n")
                    }
                    Some((loader, version)) => {
                        format!("    platform {loader} loader=\"{version}\"\n")
                    }
                    None => format!("    platform {platform}\n"),
                })
                .collect();

            format!("target {name}{kind} {{\n{platforms}}}\n")
        })
        .collect();

    format!("lock version=1\n{targets}{}\n", entries.join("\n"))
}

struct Modrinth {
    slug: &'static str,
    title: &'static str,
    version: &'static str,
    targets: &'static str,
    meta: &'static str,
}

impl Modrinth {
    fn new(slug: &'static str, title: &'static str, version: &'static str) -> Self {
        Self {
            slug,
            title,
            version,
            targets: "",
            meta: "",
        }
    }

    fn only(mut self, targets: &'static str) -> Self {
        self.targets = targets;
        self
    }

    fn meta(mut self, meta: &'static str) -> Self {
        self.meta = meta;
        self
    }

    fn locked(&self) -> String {
        let Self {
            slug,
            title,
            version,
            targets,
            meta,
        } = self;
        let targets = match *targets {
            "" => String::new(),
            targets => format!(" lock:targets=\"{targets}\""),
        };
        let file = format!("{slug}-{version}.jar");
        let hash = sha1(&file);

        format!(
            "use modrinth {slug} version=\"{version}\" lock:dir=mods {meta}{targets} {{\n    \
             download \"https://cdn.modrinth.com/data/id-{slug}/versions/v{version}/{file}\" \
             sha1=\"{hash}\" modrinth:project=\"id-{slug}\" modrinth:slug={slug} \
             modrinth:title=\"{title}\" modrinth:version=\"v{version}\"\n}}"
        )
    }
}

fn download(url: &str, directory: &str, targets: &str) -> String {
    let targets = match targets {
        "" => String::new(),
        targets => format!(" lock:targets=\"{targets}\""),
    };
    let hash = sha1(url);

    format!(
        "use download \"{url}\" lock:dir={directory}{targets} {{\n    \
         download \"{url}\" sha1=\"{hash}\"\n}}"
    )
}

fn own_file(path: &str, contents: &str) -> String {
    let hash = sha1(contents);

    format!("use file \"{path}\" {{\n    file \"{path}\" sha1=\"{hash}\"\n}}")
}

fn diff_of(before: &str, after: &str, options: &[&str]) -> String {
    let folder = TempDir::new().expect("a temp dir");
    fs::write(folder.path().join("before.lock"), before).expect("written");
    fs::write(folder.path().join("after.lock"), after).expect("written");

    run(
        folder.path(),
        &[&["before.lock", "after.lock"], options].concat(),
    )
}

fn run(folder: &Path, arguments: &[&str]) -> String {
    let output = mcman(folder, |command| {
        command.arg("diff").args(arguments);
    });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stdout).expect("utf-8")
}

const SERVER_AND_PACK: [&str; 2] = [
    "server server minecraft=1.21.1 fabric=0.16.0",
    "pack packwiz minecraft=1.21.1 fabric=0.16.0",
];

#[test]
fn a_new_version_is_one_update_even_with_another_file_name() {
    let before = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("lithium", "Lithium", "1.0").locked()],
    );
    let after = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("lithium", "Lithium", "1.1").locked()],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "updated\n  Lithium 1.0 to 1.1\n"
    );
}

#[test]
fn additions_and_removals_are_listed_with_platform_changes() {
    let before = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("lithium", "Lithium", "1.0").locked()],
    );
    let after = lockfile(
        &[
            "server server minecraft=1.21.4 quilt=0.27.0",
            "pack packwiz minecraft=1.21.4 quilt=0.27.0",
        ],
        &[Modrinth::new("sodium", "Sodium", "2.0").locked()],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "platform\n  Minecraft 1.21.1 to 1.21.4\n  Fabric Loader 0.16.0 to Quilt Loader 0.27.0\n\
         added\n  Sodium 2.0\nremoved\n  Lithium 1.0\n"
    );
}

#[test]
fn targets_are_named_only_when_a_change_misses_some() {
    let old = Modrinth::new("lithium", "Lithium", "1.0");
    let before = lockfile(&SERVER_AND_PACK, &[old.locked()]);
    let after = lockfile(
        &SERVER_AND_PACK,
        &[
            Modrinth::new("lithium", "Lithium", "1.0")
                .only("server")
                .locked(),
            Modrinth::new("lithium", "Lithium", "1.1")
                .only("pack")
                .locked(),
        ],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "updated\n  Lithium 1.0 to 1.1 (in pack)\n"
    );
}

#[test]
fn a_side_change_covers_the_target_that_lost_the_mod() {
    let before = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("jade", "Jade", "1.0").locked()],
    );
    let after = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("jade", "Jade", "1.0")
            .meta("meta:side=client")
            .only("pack")
            .locked()],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "changed\n  Jade: now client only\n"
    );
}

#[test]
fn a_mod_that_changed_source_is_an_update() {
    let before = lockfile(
        &SERVER_AND_PACK,
        &[download(
            "https://maven.example.org/jei-19.0.jar",
            "mods",
            "",
        )],
    );
    let after = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("jei", "Just Enough Items", "19.1").locked()],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "updated\n  Just Enough Items 19.0 to 19.1, now from Modrinth\n"
    );
}

#[test]
fn a_release_download_keeps_its_identity_and_shows_its_tag() {
    let release = |tag: &str| {
        lockfile(
            &["server server paper"],
            &[download(
                &format!("https://github.com/MilkBowl/Vault/releases/download/{tag}/Vault.jar"),
                "plugins",
                "",
            )],
        )
    };

    assert_eq!(
        diff_of(&release("1.7.2"), &release("1.7.3"), &[]),
        "updated\n  Vault 1.7.2 to 1.7.3\n"
    );
}

#[test]
fn a_spigot_update_is_named_and_numbered_by_its_file_not_by_ids() {
    let plugin = |id: &str, version: &str| {
        let url = format!("https://api.spiget.org/v2/resources/6245/versions/{id}/download/proxy");
        let hash = sha1(&url);

        lockfile(
            &["server server paper"],
            &[format!(
                "use spigot 6245 version=\"{id}\" lock:dir=plugins {{\n    \
                 download \"{url}\" path=\"placeholderapi-{version}.jar\" sha1=\"{hash}\"\n}}"
            )],
        )
    };

    assert_eq!(
        diff_of(
            &plugin("625258", "2.12.2"),
            &plugin("644618", "2.12.3"),
            &[]
        ),
        "updated\n  placeholderapi 2.12.2 to 2.12.3\n"
    );
}

#[test]
fn files_of_your_own_are_listed_by_where_they_go() {
    let before = lockfile(&SERVER_AND_PACK, &[own_file("options.txt", "a")]);
    let after = lockfile(
        &SERVER_AND_PACK,
        &[own_file("options.txt", "b"), own_file("motd.txt", "hi")],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "files\n  added motd.txt\n  changed options.txt\n"
    );
}

#[test]
fn a_renamed_target_still_shows_what_changed_in_it() {
    let before = lockfile(
        &["old server minecraft=1.21.1"],
        &[Modrinth::new("lithium", "Lithium", "1.0").locked()],
    );
    let after = lockfile(
        &["new server minecraft=1.21.1"],
        &[Modrinth::new("lithium", "Lithium", "1.1").locked()],
    );

    assert_eq!(
        diff_of(&before, &after, &[]),
        "updated\n  Lithium 1.0 to 1.1\ntargets\n  added new\n  removed old\n"
    );
}

#[test]
fn markdown_links_project_pages() {
    let before = lockfile(&SERVER_AND_PACK, &[]);
    let after = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("lithium", "Lithium [beta]", "1.0").locked()],
    );

    assert_eq!(
        diff_of(&before, &after, &["--markdown"]),
        "### Added\n- [Lithium \\[beta\\]](<https://modrinth.com/project/lithium>) 1.0\n"
    );
}

#[test]
fn the_same_lockfile_twice_changes_nothing() {
    let same = lockfile(
        &SERVER_AND_PACK,
        &[Modrinth::new("lithium", "Lithium", "1.0").locked()],
    );

    assert_eq!(diff_of(&same, &same, &[]), "Nothing changed.\n");
    assert_eq!(diff_of(&same, &same, &["--markdown"]), "Nothing changed.\n");
}

fn git(folder: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .current_dir(folder)
        .args(["-c", "user.name=test", "-c", "user.email=test@localhost"])
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(arguments)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {arguments:?}");
}

#[test]
fn revisions_are_read_from_git_beside_the_manifest() {
    let repository = TempDir::new().expect("a temp dir");
    let pack = repository.path().join("packs/one");
    fs::create_dir_all(&pack).expect("created");
    fs::write(pack.join("mcman.kdl"), "").expect("written");
    let lock = |version| {
        let text = lockfile(
            &SERVER_AND_PACK,
            &[Modrinth::new("lithium", "Lithium", version).locked()],
        );
        fs::write(pack.join("mcman.lock"), text).expect("written");
    };

    let everything =
        "platform\n  added Minecraft 1.21.1\n  added Fabric Loader 0.16.0\nadded\n  Lithium 1.0\n";

    git(repository.path(), &["init", "--quiet"]);
    lock("1.0");
    assert_eq!(run(&pack, &[]), everything);

    git(repository.path(), &["add", "packs/one/mcman.kdl"]);
    git(repository.path(), &["commit", "--quiet", "-m", "empty"]);
    assert_eq!(run(&pack, &[]), everything);

    git(repository.path(), &["add", "."]);
    git(repository.path(), &["commit", "--quiet", "-m", "first"]);
    git(repository.path(), &["tag", "v1"]);
    assert_eq!(run(&pack, &[]), "Nothing changed.\n");

    lock("1.1");
    assert_eq!(run(&pack, &[]), "updated\n  Lithium 1.0 to 1.1\n");

    git(repository.path(), &["commit", "--quiet", "-am", "second"]);
    assert_eq!(
        run(&pack, &["v1", "HEAD"]),
        "updated\n  Lithium 1.0 to 1.1\n"
    );
    assert_eq!(
        run(repository.path(), &["-f", "packs/one/mcman.kdl", "v1"]),
        "updated\n  Lithium 1.0 to 1.1\n"
    );
}

#[test]
fn a_name_that_is_no_file_and_no_revision_is_refused() {
    let folder = TempDir::new().expect("a temp dir");
    fs::write(folder.path().join("mcman.kdl"), "").expect("written");
    let failure = |arguments: &[&str]| {
        let output = mcman(folder.path(), |command| {
            command.arg("diff").args(arguments);
        });
        assert!(!output.status.success());

        String::from_utf8_lossy(&output.stderr).into_owned()
    };

    assert!(failure(&[]).contains("not in a git repository"));

    git(folder.path(), &["init", "--quiet"]);
    assert!(failure(&["nowhere"]).contains("neither a file nor a git revision"));
}
