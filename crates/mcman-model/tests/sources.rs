use mcman_kdl::{Errors, KdlDocument, KdlMaybeRead, KdlNode, Reader};
use mcman_model::{
    addons::{Addon, AddonSource},
    satisfies::Satisfies,
};

const WRITTEN: &[&str] = &[
    "modrinth sodium version=mc1.21 loader=fabric files=\"a.jar b.jar\"",
    "curseforge jei version=\"123\"",
    "modrinth sodium channel=beta loader=fabric",
    "curseforge jei channel=alpha",
    "hangar viaversion version=\"5.0.0\"",
    "spigot 34315 version=\"1234\"",
    "github \"owner/name\" tag=v1 asset=*.jar",
    "maven org.example thing repository=\"https://repo.example\" version=\"1.0\" classifier=api extension=zip",
    "jenkins \"https://ci.example\" job=thing build=\"12\" artifact=*.jar",
    "git \"https://example.com/x.git\" path=\"plugins/x\" rev=main",
    "git \"https://example.com/x.git\"",
    "papermc paper version=\"1.21.1\" build=\"10\" channel=beta",
    "forge server version=\"52.0.1\"",
    "neoforge client version=\"21.1.1\"",
    "buildtools craftbukkit version=\"1.21.1\" build=\"1\"",
    "buildtools",
    "fabric server loader=\"0.16.0\" installer=\"1.0.0\"",
    "download \"https://example.com/a.jar\" size=10",
    "file a.txt path=b.txt",
    "folder config",
];

const DESCRIBED: &str = "\
modrinth: id:ArgumentOrProperty(0)!, version:Property, channel:Property, loader:Property, files:Property
papermc: project:ArgumentOrProperty(0)!, version:Property, build:Property, channel:Property
fabric: install:Argument(0)!, loader:Property, installer:Property with install=server
neoforge: install:Argument(0)!, version:Property
forge: install:Argument(0)!, version:Property
hangar: project:ArgumentOrProperty(0)!, version:Property
spigot: resource:ArgumentOrProperty(0)!, version:Property
curseforge: project:ArgumentOrProperty(0)!, version:Property, channel:Property
github: repository:ArgumentOrProperty(0)!, tag:Property, asset:Property
maven: group:ArgumentOrProperty(0)!, artifact:ArgumentOrProperty(1)!, repository:Property, version:Property, classifier:Property, extension:Property
download: url:Argument(0)!, path:Property, sha1:Property, sha256:Property, sha512:Property, size:Property
jenkins: url:ArgumentOrProperty(0)!, job:Property!, build:Property, artifact:Property
buildtools: software:Argument(0), version:Property, build:Property
file: source path:Argument(0)!, path:Property, url:Property
folder: source path:Argument(0)!
git: repository url:Argument(0)!, path:Property, rev:Property";

fn read_back(line: &str) -> String {
    let document: KdlDocument = format!("use {line}").parse().unwrap();
    let mut errors = Errors::default();
    let addon = Addon::read_with(&mut Reader::new(&document.nodes()[0], &mut errors)).unwrap();

    addon.to_string()
}

#[test]
fn every_source_is_written_as_it_was_read() {
    for line in WRITTEN {
        assert_eq!(read_back(line).trim(), *line);
    }
}

#[test]
fn every_source_describes_its_entries_in_order() {
    let described: Vec<String> = AddonSource::describe_variants()
        .iter()
        .map(|variant| {
            let entries: Vec<String> = variant
                .entries
                .iter()
                .map(|entry| {
                    format!(
                        "{}:{:?}{}{}",
                        entry.entry.name,
                        entry.position,
                        if entry.required { "!" } else { "" },
                        entry
                            .only_with
                            .map(|(other, value)| format!(" with {}={value}", other.name))
                            .unwrap_or_default()
                    )
                })
                .collect();

            format!("{}: {}", variant.name, entries.join(", "))
        })
        .collect();

    assert_eq!(described, DESCRIBED.lines().collect::<Vec<_>>());
}

fn source(line: &str) -> AddonSource {
    format!("use {line}")
        .parse::<KdlNode>()
        .ok()
        .and_then(|node| Addon::read(&node, &mut Errors::default()))
        .expect("an addon")
        .source
}

fn refused(line: &str) -> Vec<(String, String)> {
    let text = format!("use {line}");
    let document: KdlDocument = text.parse().unwrap();
    let mut errors = Errors::default();
    <Addon as KdlMaybeRead>::read(&document.nodes()[0], &mut errors);

    errors
        .into_vec()
        .into_iter()
        .map(|error| {
            let written = &text[error.at.offset()..error.at.offset() + error.at.len()];

            (written.trim().to_owned(), error.message)
        })
        .collect()
}

#[test]
fn a_version_and_a_channel_are_refused_where_the_channel_is_written() {
    for line in [
        "modrinth sodium version=\"1.0\" channel=beta",
        "curseforge jei channel=beta version=latest",
    ] {
        assert_eq!(
            refused(line),
            [(
                "channel=beta".to_owned(),
                "write `version=` or `channel=`, not both".to_owned()
            )],
            "{line}"
        );
    }
}

#[test]
fn a_site_without_channels_does_not_know_the_property() {
    for line in [
        "spigot 1 channel=beta",
        "maven g a channel=beta",
        "hangar p channel=beta",
        "github \"o/r\" channel=beta",
    ] {
        assert_eq!(
            refused(line),
            [(
                "channel=beta".to_owned(),
                "unexpected property `channel`".to_owned()
            )],
            "{line}"
        );
    }
}

#[test]
fn a_channel_keeps_a_locked_version_and_beta_as_a_version_does_not() {
    let locked = source("modrinth sodium version=\"1.0\"");

    assert!(locked.satisfies(&source("modrinth sodium channel=beta")));
    assert!(!locked.satisfies(&source("modrinth sodium version=beta")));
    assert!(source("modrinth sodium channel=beta").follows_latest());
    assert!(!source("modrinth sodium version=beta").follows_latest());
}

const REUSE: &[(&str, &[&str], &[&str])] = &[
    (
        "modrinth sodium version=abc loader=fabric files=\"a.jar\"",
        &[
            "modrinth sodium loader=fabric files=\"a.jar\"",
            "modrinth sodium version=latest loader=fabric files=\"a.jar\"",
            "modrinth sodium version=abc loader=fabric files=\"a.jar\"",
            "modrinth sodium channel=alpha loader=fabric files=\"a.jar\"",
        ],
        &[
            "modrinth sodium version=abd loader=fabric files=\"a.jar\"",
            "modrinth lithium loader=fabric files=\"a.jar\"",
            "modrinth sodium files=\"a.jar\"",
            "modrinth sodium loader=fabric",
            "curseforge sodium",
        ],
    ),
    (
        "curseforge jei version=\"1\"",
        &[
            "curseforge jei",
            "curseforge jei version=latest",
            "curseforge jei version=\"1\"",
            "curseforge jei channel=beta",
        ],
        &["curseforge jei version=\"2\"", "curseforge rei"],
    ),
    (
        "papermc paper version=\"1.21.1\" build=\"5\"",
        &[
            "papermc paper",
            "papermc paper version=latest build=latest",
            "papermc paper channel=beta",
        ],
        &[
            "papermc paper build=\"6\"",
            "papermc paper version=\"1.20\"",
            "papermc folia",
        ],
    ),
    (
        "fabric server loader=\"1\" installer=\"2\"",
        &[
            "fabric server",
            "fabric server loader=latest installer=latest",
        ],
        &[
            "fabric server loader=\"3\"",
            "fabric server installer=\"3\"",
            "fabric client",
        ],
    ),
    (
        "neoforge server version=\"1\"",
        &["neoforge server", "neoforge server version=latest"],
        &["neoforge server version=\"2\"", "neoforge client"],
    ),
    (
        "forge server version=\"1\"",
        &["forge server", "forge server version=latest"],
        &["forge server version=\"2\"", "forge client"],
    ),
    (
        "hangar worldedit version=\"1\"",
        &["hangar worldedit", "hangar worldedit version=latest"],
        &["hangar worldedit version=\"2\"", "hangar other"],
    ),
    (
        "spigot 1 version=2",
        &["spigot 1", "spigot 1 version=latest"],
        &["spigot 1 version=3", "spigot 4"],
    ),
    (
        "github \"o/r\" tag=v1 asset=\"mod-1.jar\"",
        &[
            "github \"o/r\"",
            "github \"o/r\" tag=latest asset=\"mod-*.jar\"",
        ],
        &[
            "github \"o/r\" tag=v2",
            "github \"o/r\" asset=\"other-*\"",
            "github \"o/s\"",
        ],
    ),
    (
        "maven g a repository=r version=\"1\" classifier=c extension=jar",
        &[
            "maven g a repository=r classifier=c extension=jar",
            "maven g a repository=r version=latest classifier=c extension=jar",
        ],
        &[
            "maven g a repository=r version=\"2\" classifier=c extension=jar",
            "maven g a repository=s classifier=c extension=jar",
            "maven g a repository=r extension=jar",
            "maven g a repository=r classifier=c",
            "maven g b repository=r classifier=c extension=jar",
            "maven h a repository=r classifier=c extension=jar",
        ],
    ),
    (
        "jenkins \"https://ci\" job=j build=\"5\" artifact=\"a.jar\"",
        &[
            "jenkins \"https://ci\" job=j",
            "jenkins \"https://ci\" job=j build=latest artifact=\"*.jar\"",
        ],
        &[
            "jenkins \"https://ci\" job=j build=\"6\"",
            "jenkins \"https://ci\" job=j artifact=\"b*\"",
            "jenkins \"https://ci\" job=k",
            "jenkins \"https://other\" job=j",
        ],
    ),
    (
        "buildtools version=\"1\" build=\"2\"",
        &["buildtools", "buildtools version=latest build=latest"],
        &[
            "buildtools craftbukkit",
            "buildtools version=\"3\"",
            "buildtools build=\"3\"",
        ],
    ),
    (
        "file \"./a\"",
        &["file \"./a\""],
        &["file \"./b\"", "file \"./a\" url=\"https://x/a\""],
    ),
    ("folder \"./a\"", &["folder \"./a\""], &["folder \"./b\""]),
    (
        "git \"https://x/r.git\" rev=abc",
        &["git \"https://x/r.git\" rev=abc"],
        &[
            "git \"https://x/r.git\"",
            "git \"https://x/r.git\" rev=abd",
            "git \"https://x/s.git\" rev=abc",
            "git \"https://x/r.git\" path=\"sub\" rev=abc",
        ],
    ),
    (
        "download \"https://x/a.jar\" sha1=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa size=3",
        &[
            "download \"https://x/a.jar\" sha1=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa size=3",
            "download \"https://x/a.jar\"",
        ],
        &[
            "download \"https://x/a.jar\" sha1=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "download \"https://x/a.jar\" size=4",
            "download \"https://x/b.jar\"",
            "download \"https://x/a.jar\" path=\"b.jar\"",
        ],
    ),
];

#[test]
fn a_locked_source_is_reused_only_for_a_line_it_answers() {
    for (locked, reused, not_reused) in REUSE {
        for (written, is_reused) in reused
            .iter()
            .map(|line| (line, true))
            .chain(not_reused.iter().map(|line| (line, false)))
        {
            assert_eq!(
                source(locked).satisfies(&source(written)),
                is_reused,
                "locked `{locked}`, written `{written}`"
            );
        }
    }
}

#[test]
fn a_server_buildtools_cannot_build_is_refused_by_name() {
    assert_eq!(
        refused("buildtools paper"),
        [(
            "paper".to_owned(),
            "unknown server `paper`, expected `spigot` or `craftbukkit`".to_owned()
        )]
    );
}
