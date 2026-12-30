use std::io::{Cursor, Write};

use mcman_check::{
    finding::Finding,
    report::{check_targets, check_without_downloading, CheckedTarget},
};
use mcman_output::TaskReporter;
use mcman_resolve::{project::Project, selection::TargetSelection};
use mcman_test_support::{fake_server::FakeServer, scratch_project::ScratchProject};
use zip::{write::FileOptions, ZipWriter};

const NEOFORGE: &[(&str, &str)] = &[("minecraft", "1.21.1"), ("neoforge", "21.1.251")];
const FABRIC: &[(&str, &str)] = &[("minecraft", "1.21.1"), ("fabric", "0.16.0")];
const QUILT: &[(&str, &str)] = &[("minecraft", "1.21.1"), ("quilt", "0.27.0")];
const PAPER: &[(&str, &str)] = &[("minecraft", "1.21.1"), ("paper", "130")];
const SERVER: &[(&str, &str)] = &[("server", "server")];

struct Jar {
    name: &'static str,
    meta: &'static str,
    bytes: Vec<u8>,
}

impl Jar {
    fn with(name: &'static str, files: &[(&str, &[u8])]) -> Self {
        Self {
            name,
            meta: "",
            bytes: zipped(files),
        }
    }

    fn fabric(name: &'static str, id: &str, version: &str, more: &str) -> Self {
        let json = fabric_json(id, version, more);

        Self::with(name, &[("fabric.mod.json", json.as_bytes())])
    }

    fn neoforge(name: &'static str, id: &str, version: &str, more: &str) -> Self {
        let toml = neoforge_toml(id, version, more);

        Self::with(name, &[("META-INF/neoforge.mods.toml", toml.as_bytes())])
    }

    fn plugin(name: &'static str, yml: &str) -> Self {
        Self::with(name, &[("plugin.yml", yml.as_bytes())])
    }

    fn meta(mut self, meta: &'static str) -> Self {
        self.meta = meta;
        self
    }
}

fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, contents) in files {
        archive
            .start_file(*path, FileOptions::default())
            .expect("starts a file");
        archive.write_all(contents).expect("writes into the jar");
    }

    archive.finish().expect("finishes the jar").into_inner()
}

fn fabric_json(id: &str, version: &str, more: &str) -> String {
    format!(r#"{{"schemaVersion": 1, "id": "{id}", "version": "{version}"{more}}}"#)
}

fn neoforge_toml(id: &str, version: &str, more: &str) -> String {
    format!("[[mods]]\nmodId = \"{id}\"\nversion = \"{version}\"\n{more}")
}

fn needs(owner: &str, id: &str, range: &str, kind: &str) -> String {
    format!(
        "[[dependencies.{owner}]]\nmodId = \"{id}\"\ntype = \"{kind}\"\nversionRange = \"{range}\"\n"
    )
}

fn project(platforms: &[(&str, &str)], targets: &[(&str, &str)], jars: &[Jar]) -> ScratchProject {
    let platform_lines: String = platforms
        .iter()
        .map(|(name, version)| match *name {
            "minecraft" => format!("    platform {name} version=\"{version}\"\n"),
            "paper" | "velocity" => format!("    platform {name} build=\"{version}\"\n"),
            _ => format!("    platform {name} loader=\"{version}\"\n"),
        })
        .collect();
    let folder = if platforms.iter().any(|(name, _)| *name == "paper") {
        "plugins"
    } else {
        "mods"
    };
    let entries: String = jars
        .iter()
        .map(|jar| format!("    use file \"jars/{}\" {}\n", jar.name, jar.meta))
        .collect();
    let declared: String = targets
        .iter()
        .map(|(name, kind)| format!("target {name} path=\"build/{name}\" type={kind}\n"))
        .collect();
    let manifest = format!(
        "meta name=test version=\"1\"\n{}\ndir {folder} {{\n{entries}}}\n{declared}",
        platform_lines.replace("    ", "")
    );
    let locked: String = targets
        .iter()
        .map(|(name, kind)| format!("target {name} type={kind} {{\n{platform_lines}}}\n"))
        .collect();

    let project = ScratchProject::new(&manifest);
    project.write("mcman.lock", &format!("lock version=1\n{locked}"));
    std::fs::create_dir_all(project.path("jars")).expect("a directory");
    for jar in jars {
        std::fs::write(project.path(&format!("jars/{}", jar.name)), &jar.bytes)
            .expect("writes the jar");
    }

    project
}

fn line(target: &str, finding: &Finding) -> String {
    let fix = finding
        .fix
        .as_ref()
        .map(|fix| format!(" ({fix})"))
        .unwrap_or_default();

    format!("{target} {:?}: {}{fix}", finding.severity, finding.problem)
}

async fn check(project: &ScratchProject) -> Vec<String> {
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));
    let report = check_targets(
        &project.context().await,
        &loaded,
        &TargetSelection::All,
        &TaskReporter::open(),
    )
    .await
    .expect("checks");
    report
        .broken
        .into_all_errors()
        .expect("everything resolves");

    report
        .targets
        .iter()
        .flat_map(|target| {
            target
                .findings
                .iter()
                .map(|finding| line(&target.name, finding))
        })
        .collect()
}

async fn assert_findings(project: ScratchProject, expected: &[&str]) {
    let mut found = check(&project).await;
    let mut expected: Vec<String> = expected.iter().map(ToString::to_string).collect();
    found.sort();
    expected.sort();

    assert_eq!(found, expected);
}

#[tokio::test]
async fn fabric_dependencies_breaks_and_conflicts() {
    let jars = [
        Jar::fabric(
            "a.jar",
            "a",
            "1.0",
            r#", "depends": {"b": ">=2", "c": "*", "minecraft": "1.21.x", "java": ">=21",
                 "fabricloader": ">=0.15"},
               "breaks": {"d": "<2"}, "conflicts": {"e": "*"}"#,
        ),
        Jar::fabric("b.jar", "b", "1.0", ""),
        Jar::fabric("d.jar", "d", "1.0", ""),
        Jar::fabric("e.jar", "e", "1.0", ""),
    ];

    assert_findings(
        project(FABRIC, SERVER, &jars),
        &[
            "server Error: a needs b 2 or newer, but 1.0 is there",
            "server Error: a needs c, which is missing",
            "server Error: a does not work with d 1.0",
            "server Warning: a may have problems with e 1.0",
        ],
    )
    .await;
}

#[tokio::test]
async fn bundled_and_provided_mods_count() {
    let inside = zipped(&[(
        "fabric.mod.json",
        fabric_json("inside", "3.0", "").as_bytes(),
    )]);
    let outer = fabric_json(
        "a",
        "1.0",
        r#", "depends": {"inside": "^3", "alias": "*"}, "jars": [{"file": "jars/inside.jar"}]"#,
    );
    let jars = [
        Jar::with(
            "a.jar",
            &[
                ("fabric.mod.json", outer.as_bytes()),
                ("jars/inside.jar", &inside),
            ],
        ),
        Jar::fabric("b.jar", "b", "1.0", r#", "provides": ["alias"]"#),
    ];

    assert_findings(project(FABRIC, SERVER, &jars), &[]).await;
}

#[tokio::test]
async fn client_only_mods_on_a_server() {
    let jars = [
        Jar::fabric("a.jar", "a", "1.0", r#", "depends": {"screen": "*"}"#),
        Jar::fabric(
            "screen.jar",
            "screen",
            "1.0",
            r#", "environment": "client", "depends": {"gone": "*"}"#,
        ),
    ];
    let targets = [("server", "server"), ("client", "client")];

    assert_findings(
        project(FABRIC, &targets, &jars),
        &[
            "server Warning: screen only works on a client (add `meta:side=client` to screen.jar)",
            "client Error: screen needs gone, which is missing",
        ],
    )
    .await;
}

#[tokio::test]
async fn a_dependency_left_out_by_its_side() {
    let jars = [
        Jar::fabric("a.jar", "a", "1.0", r#", "depends": {"b": "*"}"#),
        Jar::fabric("b.jar", "b", "1.0", "").meta("meta:side=client"),
    ];
    let targets = [("server", "server"), ("client", "client")];

    assert_findings(
        project(FABRIC, &targets, &jars),
        &["server Error: a needs b, which is missing (b.jar has it, but is set to `meta:side=client`)"],
    )
    .await;
}

#[tokio::test]
async fn second_copies_by_loader() {
    let fabric = [
        Jar::fabric("new.jar", "a", "2.0", ""),
        Jar::fabric("old.jar", "a", "1.0", ""),
    ];
    assert_findings(
        project(FABRIC, SERVER, &fabric),
        &["server Warning: a is there twice: new.jar and old.jar, only new.jar loads"],
    )
    .await;

    let quilt = [
        Jar::fabric("new.jar", "a", "2.0", ""),
        Jar::fabric("old.jar", "a", "1.0", ""),
    ];
    assert_findings(
        project(QUILT, SERVER, &quilt),
        &["server Error: a is there twice: new.jar and old.jar"],
    )
    .await;

    let neoforge = [
        Jar::neoforge("new.jar", "a", "2.0", ""),
        Jar::neoforge("old.jar", "a", "1.0", ""),
    ];
    assert_findings(
        project(NEOFORGE, SERVER, &neoforge),
        &["server Warning: a is there twice: new.jar and old.jar, only new.jar loads"],
    )
    .await;

    let paper = [
        Jar::plugin("new.jar", "name: A\nversion: 2\n"),
        Jar::plugin("old.jar", "name: A\nversion: 1\n"),
    ];
    assert_findings(
        project(PAPER, SERVER, &paper),
        &["server Error: A is there twice: new.jar and old.jar"],
    )
    .await;
}

#[tokio::test]
async fn neoforge_dependencies() {
    let more = [
        needs("a", "neoforge", "[21.1.300,)", "required"),
        needs("a", "minecraft", "[1.21,1.21.1)", "required"),
        needs("a", "b", "[2,)", "optional"),
        needs("a", "c", "[1,)", "required"),
        needs("a", "d", "[1,)", "incompatible"),
        needs("a", "e", "", "discouraged"),
        needs("a", "absent", "[1,)", "optional"),
        needs("a", "unversioned", "[5,)", "required"),
    ]
    .concat();
    let jars = [
        Jar::neoforge("a.jar", "a", "1.0", &more),
        Jar::neoforge("b.jar", "b", "1.0", ""),
        Jar::neoforge("d.jar", "d", "1.5", ""),
        Jar::neoforge("e.jar", "e", "1.0", ""),
        Jar::neoforge("unversioned.jar", "unversioned", "${file.jarVersion}", ""),
    ];

    assert_findings(
        project(NEOFORGE, SERVER, &jars),
        &[
            "server Error: a needs NeoForge 21.1.300 or newer, but this is 21.1.251",
            "server Error: a only works with b 2 or newer, but 1.0 is there",
            "server Error: a needs c 1 or newer, which is missing",
            "server Error: a does not work with d 1.5",
            "server Warning: a may have problems with e 1.0",
        ],
    )
    .await;
}

#[tokio::test]
async fn a_mod_for_another_minecraft() {
    let more = needs("a", "minecraft", "[1.22,)", "required");
    let jars = [Jar::neoforge("a.jar", "a", "1.0", &more)];

    assert_findings(
        project(NEOFORGE, SERVER, &jars),
        &["server Error: a needs Minecraft 1.22 or newer, but this is 1.21.1"],
    )
    .await;
}

#[tokio::test]
async fn jars_for_another_loader() {
    let more = needs("a", "f", "[1,)", "required");
    let both = [
        (
            "fabric.mod.json",
            fabric_json("both", "1.0", "").into_bytes(),
        ),
        (
            "META-INF/neoforge.mods.toml",
            neoforge_toml("both", "1.0", "").into_bytes(),
        ),
    ];
    let both: Vec<(&str, &[u8])> = both
        .iter()
        .map(|(path, contents)| (*path, contents.as_slice()))
        .collect();
    let jars = [
        Jar::neoforge("a.jar", "a", "1.0", &more),
        Jar::fabric("fabric.jar", "f", "1.0", ""),
        Jar::with("both.jar", &both),
        Jar::with("library.jar", &[("some/Class.class", b"")]),
    ];

    assert_findings(
        project(NEOFORGE, SERVER, &jars),
        &[
            "server Warning: fabric.jar is made for Fabric, so NeoForge does not load it",
            "server Error: a needs f 1 or newer, which is missing (fabric.jar has it, but is made for Fabric)",
        ],
    )
    .await;
}

#[tokio::test]
async fn neoforge_entry_points_for_the_client() {
    let toml = neoforge_toml("a", "1.0", "");
    let class = class_with_mod_annotation("CLIENT");
    let jars = [Jar::with(
        "a.jar",
        &[
            ("META-INF/neoforge.mods.toml", toml.as_bytes()),
            ("a/A.class", &class),
        ],
    )];

    assert_findings(
        project(NEOFORGE, SERVER, &jars),
        &["server Warning: a only works on a client (add `meta:side=client` to a.jar)"],
    )
    .await;
}

#[tokio::test]
async fn quilt_dependencies() {
    let quilt = br#"{"schema_version": 1, "quilt_loader": {"id": "a", "version": "1.0",
        "depends": [
            {"id": "b", "versions": "1.2"},
            {"id": "c", "unless": "b"},
            {"id": "d", "optional": true},
            [{"id": "e"}, {"id": "f"}]
        ],
        "breaks": [{"id": "g"}]
    }}"#;
    let jars = [
        Jar::with("a.jar", &[("quilt.mod.json", quilt)]),
        Jar::fabric("b.jar", "b", "1.9", ""),
        Jar::fabric("g.jar", "g", "1.0", ""),
    ];

    assert_findings(
        project(QUILT, SERVER, &jars),
        &[
            "server Error: a needs e or f, which is missing",
            "server Error: a does not work with g 1.0",
        ],
    )
    .await;
}

#[tokio::test]
async fn plugins() {
    let paper = "name: P\nversion: '1'\ndependencies:\n  server:\n    Needed:\n      load: BEFORE\n    Extra:\n      required: false\n";
    let jars = [
        Jar::plugin(
            "a.jar",
            "name: A\nversion: 1\napi-version: '1.21.4'\ndepend: [Vault]\nsoftdepend: [Other]\n",
        ),
        Jar::plugin(
            "b.jar",
            "name: B\nversion: 1\napi-version: '1.21'\ndepend: [c]\n",
        ),
        Jar::plugin("c.jar", "name: C\nversion: 1\n"),
        Jar::with("p.jar", &[("paper-plugin.yml", paper.as_bytes())]),
    ];

    assert_findings(
        project(PAPER, SERVER, &jars),
        &[
            "server Error: A needs Vault, which is missing",
            "server Error: A needs Minecraft 1.21.4 or newer, but this is 1.21.1",
            "server Error: P needs Needed, which is missing",
        ],
    )
    .await;
}

#[tokio::test]
async fn a_line_break_inside_a_json_string_does_not_hide_a_mod() {
    let broken_across_lines =
        "{\"schemaVersion\":1,\"id\":\"b\",\"version\":\"1.0\",\"description\":\"two\nlines\"}";
    let jars = [
        Jar::fabric("a.jar", "a", "1.0", r#", "depends": {"b": "*"}"#),
        Jar::with(
            "b.jar",
            &[("fabric.mod.json", broken_across_lines.as_bytes())],
        ),
    ];

    assert_findings(project(FABRIC, SERVER, &jars), &[]).await;
}

#[tokio::test]
async fn a_repeated_key_does_not_hide_a_plugin() {
    let jars = [
        Jar::plugin("a.jar", "name: A\nversion: 1\ndepend: [B]\n"),
        Jar::plugin("b.jar", "name: B\nversion: 1\nauthor: x\nauthor: y\n"),
    ];

    assert_findings(project(PAPER, SERVER, &jars), &[]).await;
}

#[tokio::test]
async fn a_dependency_written_oddly_does_not_hide_a_mod() {
    let needs_both = [
        needs("a", "b", "[1,)", "required"),
        needs("a", "c", "[1,)", "required"),
    ]
    .concat();
    let a = neoforge_toml("a", "1.0", &needs_both);
    let b = neoforge_toml("b", "1.0", "[[dependencies]]\nmodId = \"minecraft\"\n");
    let c = neoforge_toml(
        "c",
        "1.0",
        "[[dependencies.c]]\nmodId = \"minecraft\"\nmandatory = \"true\"\n",
    );
    let jars = [
        Jar::with("a.jar", &[("META-INF/neoforge.mods.toml", a.as_bytes())]),
        Jar::with("b.jar", &[("META-INF/neoforge.mods.toml", b.as_bytes())]),
        Jar::with("c.jar", &[("META-INF/neoforge.mods.toml", c.as_bytes())]),
    ];

    assert_findings(project(NEOFORGE, SERVER, &jars), &[]).await;
}

#[tokio::test]
async fn jars_that_cannot_be_read() {
    let jars = [
        Jar {
            name: "text.jar",
            meta: "",
            bytes: b"not a zip".to_vec(),
        },
        Jar::with("broken.jar", &[("fabric.mod.json", b"{")]),
    ];
    let found = check(&project(FABRIC, SERVER, &jars)).await;

    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found.contains(
        &"server Warning: text.jar was not fully checked, it is not a jar file".to_owned()
    ));
    assert!(found
        .iter()
        .any(|line| line.contains("broken.jar was not fully checked, bad fabric.mod.json")));
}

fn class_with_mod_annotation(dist: &str) -> Vec<u8> {
    let texts = [
        "a/A",
        "java/lang/Object",
        "RuntimeVisibleAnnotations",
        "Lnet/neoforged/fml/common/Mod;",
        "dist",
        "Lnet/neoforged/api/distmarker/Dist;",
        dist,
    ];
    let mut class = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 65];
    let word = |class: &mut Vec<u8>, value: u16| class.extend(value.to_be_bytes());

    word(&mut class, texts.len() as u16 + 3);
    for text in texts {
        class.push(1);
        word(&mut class, text.len() as u16);
        class.extend(text.as_bytes());
    }
    for name in [1, 2] {
        class.push(7);
        word(&mut class, name);
    }
    for value in [0x21, 8, 9, 0, 0, 0, 1, 3] {
        word(&mut class, value);
    }
    let annotations = [
        &1u16.to_be_bytes()[..],
        &4u16.to_be_bytes(),
        &1u16.to_be_bytes(),
        &5u16.to_be_bytes(),
        b"[",
        &1u16.to_be_bytes(),
        b"e",
        &6u16.to_be_bytes(),
        &7u16.to_be_bytes(),
    ]
    .concat();
    class.extend((annotations.len() as u32).to_be_bytes());
    class.extend(annotations);

    class
}

async fn check_from_the_store(project: &ScratchProject) -> Option<Vec<CheckedTarget>> {
    let loaded = Project::load(project.path("mcman.kdl"))
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));

    check_without_downloading(&project.context().await, &loaded)
        .await
        .expect("checks")
}

fn lines_of(targets: &[CheckedTarget]) -> Vec<String> {
    targets
        .iter()
        .flat_map(|target| {
            target
                .findings
                .iter()
                .map(|finding| line(&target.name, finding))
        })
        .collect()
}

fn declared_lines(manifest: &str, finding: &Finding) -> Vec<String> {
    finding
        .manifest_entries
        .iter()
        .map(|entry| {
            let written = &manifest[entry.span.offset()..entry.span.offset() + entry.span.len()];

            written.trim().to_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_store_alone_finds_what_a_check_did() {
    let jars = [Jar::fabric(
        "a.jar",
        "a",
        "1.0",
        r#", "depends": {"c": "*"}"#,
    )];
    let project = project(FABRIC, SERVER, &jars);
    assert!(check_from_the_store(&project).await.is_none());

    let checked = check(&project).await;
    let again = check_from_the_store(&project).await.expect("all is locked");

    assert_eq!(lines_of(&again), checked);
    assert_eq!(checked, ["server Error: a needs c, which is missing"]);
}

#[tokio::test]
async fn an_entry_the_lock_does_not_have_says_nothing() {
    let jars = [Jar::fabric("a.jar", "a", "1.0", "")];
    let project = project(FABRIC, SERVER, &jars);
    check(&project).await;
    let manifest = project.read("mcman.kdl");
    project.write("jars/new.jar", "not locked yet");

    project.write(
        "mcman.kdl",
        &manifest.replace(
            "dir mods {\n",
            "dir mods {\n    use file \"jars/new.jar\"\n",
        ),
    );
    assert!(check_from_the_store(&project).await.is_none());

    project.write("mcman.kdl", &manifest);
    assert!(check_from_the_store(&project).await.is_some());

    project.write("jars/a.jar", "rebuilt since it was locked");
    assert!(check_from_the_store(&project).await.is_none());
}

#[tokio::test]
async fn a_jar_missing_from_the_store_is_not_downloaded() {
    let server = FakeServer::start([("/a.jar", "jar bytes")]);
    let project = ScratchProject::new(&format!(
        "dir mods {{\n    use download \"{}/a.jar\"\n}}\ntarget server path=\"build\"\n",
        server.url
    ));
    check(&project).await;
    let requests = server.requests();
    assert!(check_from_the_store(&project).await.is_some());

    std::fs::remove_dir_all(project.path("store")).expect("empties the store");

    assert!(check_from_the_store(&project).await.is_none());
    assert_eq!(server.requests(), requests);
}

#[tokio::test]
async fn a_finding_names_every_entry_it_comes_from() {
    let jars = [
        Jar::fabric("a.jar", "a", "1.0", r#", "depends": {"c": "*"}"#),
        Jar::fabric("b.jar", "b", "1.0", r#", "depends": {"c": "*"}"#),
    ];
    let project = project(FABRIC, SERVER, &jars);
    check(&project).await;

    let targets = check_from_the_store(&project).await.expect("all is locked");

    assert_eq!(
        declared_lines(&project.read("mcman.kdl"), &targets[0].findings[0]),
        ["use file \"jars/a.jar\"", "use file \"jars/b.jar\""]
    );
}

#[tokio::test]
async fn one_source_in_two_folders_keeps_its_own_entry() {
    let jar = Jar::plugin("a.jar", "name: a\nversion: '1.0'\ndepend: [c]\nmain: a.A\n");
    let platforms = [("minecraft", "1.21.1"), ("paper", "130")];
    let project = project(&platforms, SERVER, &[jar]);
    let manifest = project.read("mcman.kdl").replace(
        "target server",
        "dir mods {\n    use file \"jars/a.jar\"  // second\n}\ntarget server",
    );
    project.write("mcman.kdl", &manifest);
    check(&project).await;

    let targets = check_from_the_store(&project).await.expect("all is locked");
    let finding = &targets[0].findings[0];

    assert_eq!(finding.manifest_entries.len(), 1);
    assert!(
        finding.manifest_entries[0].span.offset() < manifest.find("dir mods").expect("a second"),
        "{finding:?}"
    );
}

#[tokio::test]
async fn a_removed_entry_is_left_out_without_locking_again() {
    let jars = [
        Jar::fabric("a.jar", "a", "1.0", r#", "depends": {"c": "*"}"#),
        Jar::fabric("c.jar", "c", "1.0", ""),
    ];
    let project = project(FABRIC, SERVER, &jars);
    assert_eq!(check(&project).await, Vec::<String>::new());
    let manifest = project.read("mcman.kdl");

    project.write(
        "mcman.kdl",
        &manifest.replace("    use file \"jars/c.jar\" \n", ""),
    );
    let targets = check_from_the_store(&project).await.expect("all is locked");

    assert_eq!(
        lines_of(&targets),
        ["server Error: a needs c, which is missing"]
    );
}
