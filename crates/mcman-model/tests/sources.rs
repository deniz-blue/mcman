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
