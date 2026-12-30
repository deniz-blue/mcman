mod common;

use std::fmt::Write;

use common::modrinth_addon;
use mcman_edit::{
    kdl::KdlPack, Edit, EditError, Entry, EntryId, FieldValue, InsertionPoint, NewAddon,
    PackDocument, ReleaseFile,
};
use mcman_model::addons::AddonSource;
use mcman_types::Side;

fn pack(text: &str) -> KdlPack {
    KdlPack::parse("mcman.kdl".into(), "test".into(), text.into()).unwrap()
}

fn id(id: &str) -> EntryId {
    EntryId(id.to_owned())
}

fn release(number: &str) -> ReleaseFile {
    ReleaseFile {
        version_id: "AbCd1234".into(),
        version_number: number.into(),
        file_name: "x.jar".into(),
        url: "https://example.com/x.jar".into(),
        sha512: "0".repeat(128),
        sha1: String::new(),
        size: None,
    }
}

fn add(place: InsertionPoint, side: Option<Side>) -> Edit {
    let iris = NewAddon {
        side,
        ..modrinth_addon("iris", "Iris", "p", "mods", release("1"))
    };

    Edit::Add {
        place,
        addon: Box::new(iris),
    }
}

fn set(entry: &str, name: &str, value: &str) -> Edit {
    Edit::SetField {
        id: id(entry),
        name: name.to_owned(),
        value: (!value.is_empty()).then(|| FieldValue::Text(value.to_owned())),
    }
}

fn move_to(entry: &str, place: InsertionPoint) -> Edit {
    Edit::Move {
        id: id(entry),
        place,
    }
}

fn into(entry: &str) -> InsertionPoint {
    InsertionPoint::Into(id(entry))
}

fn edited(text: &str, edit: &Edit) -> String {
    let mut pack = pack(text);
    pack.apply(edit).expect("applies");
    pack.text().to_owned()
}

fn list(pack: &KdlPack, entries: &[Entry], depth: usize, shown: &mut String) {
    for entry in entries {
        let actions = pack.actions(entry);
        let version = entry.version();
        let number = version
            .number()
            .map_or_else(String::new, |number| format!(" {number}"));
        let marks: String = [
            (" pinned", entry.is_pinned()),
            (" latest", entry.follows_latest()),
            (" [side]", actions.set_side),
            (" [update]", actions.update),
            (" [pin]", actions.pin),
            (" !", entry.problem.is_some()),
        ]
        .into_iter()
        .filter_map(|(mark, is_shown)| is_shown.then_some(mark))
        .collect();
        writeln!(shown, "{:depth$}{}{number}{marks}", "", entry.name).unwrap();
        list(pack, &entry.children, depth + 2, shown);
    }
}

const EVERY_NODE: &str = r#"meta name="neko" version="1.0"
platform minecraft version="1.21.1"
platform neoforge
include mrpack {
    use modrinth season
    exclude modrinth sodium
}
dir mods meta:side=client {
    use modrinth sodium version="ZzZz9999"
    use curseforge jei
    use modrint typo
    use file
}
package "built" {
    use git "https://example.com/a.git"
    build {
        execute "make all"
    }
    select "out.jar"
}
group server {
    platform paper
    dir plugins {
        use modrinth luckperms
    }
    target smp path="./smp" type=server
}
"#;

#[test]
fn a_manifest_shows_every_line_with_what_can_be_done_to_it() {
    let pack = pack(EVERY_NODE);
    let entries = pack.entries();
    let mut shown = String::new();
    list(&pack, &entries, 0, &mut shown);

    assert_eq!(
        shown,
        "minecraft 1.21.1
neoforge latest
season
  season latest [update]
  exclude modrinth sodium
mods [side]
  sodium ZzZz9999 pinned [side] [update]
  jei latest [side] [pin]
  use modrint typo [side] !
  use file [side] !
built [side]
  https://example.com/a.git latest
  build
    make all
  out.jar
server
  paper latest
  plugins [side]
    luckperms latest [side] [update]
  smp
"
    );
    let top = pack.pack_entry();
    assert_eq!(
        (top.name.as_str(), top.version().number()),
        ("neko", Some("1.0"))
    );
    let luckperms = &entries[5].children[1].children[0];
    let here = Entry::header_above(&entries, &luckperms.id).expect("inside a group");
    assert!(here.loaders.contains(&"paper".to_owned()), "{here:?}");
    assert_eq!(here.targets.len(), 1, "{here:?}");
    assert_eq!(Entry::header_above(&entries, &entries[0].id), None);
    let at = |needle: &str| pack.entry_at(EVERY_NODE.find(needle).unwrap());
    assert_eq!(at("jei"), Some(id("4/1")));
    assert!(pack.problems()[0].to_string().starts_with("line 11: "));
    let not_optional = self::pack("use modrinth sodium meta:on-by-default=#true\n");
    assert_eq!(
        not_optional.problems()[0].to_string(),
        "line 1: `meta:on-by-default` needs `meta:optional=#true`"
    );
}

const COMMENTED: &str = r#"// a pack
platform minecraft version="1.21.1"

dir mods {
	// the factory
	use modrinth create version="6.0.0" meta:side=client // beside

	// performance
	use modrinth lithium
	use modrinth   sodium   /* odd   spacing */
}

group server {
	dir config {
		use file "./luckperms.conf"
	}
}
"#;

#[test]
fn a_session_of_edits_keeps_the_comments_and_spacing() {
    let mut pack = pack(COMMENTED);
    let release = ReleaseFile {
        version_id: "NewVers1".into(),
        ..release("6.0.10")
    };
    for edit in [
        Edit::SetVersion {
            id: id("1/0"),
            release: release.clone(),
        },
        set("1/0", "meta:side", "server"),
        Edit::Pin {
            id: id("1/1"),
            release,
        },
        add(into("1"), None),
        move_to("1/0", into("2/0")),
        Edit::Remove { id: id("1/1") },
    ] {
        pack.apply(&edit).expect("applies");
    }

    assert_eq!(
        pack.text(),
        r#"// a pack
platform minecraft version="1.21.1"

dir mods {

	// performance
	use modrinth lithium version=NewVers1
	use modrinth iris
}

group server {
	dir config {
		use file "./luckperms.conf"
		// the factory
		use modrinth create version="6.0.10" meta:side=server // beside
	}
}
"#
    );
    assert_eq!(pack.entries_to_resolve_again(), ["iris"]);
    pack.apply(&Edit::Remove { id: id("1/1") })
        .expect("applies");
    assert!(pack.entries_to_resolve_again().is_empty());
}

#[test]
fn removing_a_line_takes_its_own_comment_and_nothing_else() {
    for comment in [
        "\t/* why */\n",
        "\t/*\n\t * why\n\t */\n",
        "\t// first\n\t/* then\n\t*/\n\t// last\n",
    ] {
        let text = format!("dir mods {{\n\tuse modrinth a\n\n{comment}\tuse modrinth b\n}}\n");
        assert_eq!(
            edited(&text, &Edit::Remove { id: id("0/1") }),
            "dir mods {\n\tuse modrinth a\n\n}\n",
            "{comment}"
        );
    }
    for kept in ["\t/* use modrinth off */\n", "\t// use modrinth off\n"] {
        let text =
            format!("dir mods {{\n\tuse modrinth a\n{kept}\t// why b\n\tuse modrinth b\n}}\n");
        assert_eq!(
            edited(&text, &Edit::Remove { id: id("0/1") }),
            format!("dir mods {{\n\tuse modrinth a\n{kept}}}\n")
        );
    }
    let run = "dir mods {\n\t/* tech */\n\tuse modrinth a /* mine */\n\tuse modrinth b\n}\n";
    assert_eq!(
        edited(run, &Edit::Remove { id: id("0/0") }),
        "dir mods {\n\t/* tech */\n\tuse modrinth b\n}\n"
    );
}

#[test]
fn blocks_open_up_and_line_endings_stay() {
    for (before, after) in [
        ("dir mods {}\n", "dir mods {\n\tuse modrinth iris\n}\n"),
        (
            "dir mods // c\n",
            "dir mods {\n\tuse modrinth iris\n} // c\n",
        ),
        (
            "dir mods { use modrinth a }\n",
            "dir mods {\n\tuse modrinth a\n\tuse modrinth iris\n}\n",
        ),
        (
            "dir mods {\r\n    use modrinth a\r\n}\r\n",
            "dir mods {\r\n    use modrinth a\r\n    use modrinth iris\r\n}\r\n",
        ),
    ] {
        assert_eq!(edited(before, &add(into("0"), None)), after, "{before:?}");
    }
    assert_eq!(
        edited(
            "dir mods {\n\tuse modrinth a\n\tuse modrinth c\n}\n",
            &add(InsertionPoint::After(id("0/0")), None)
        ),
        "dir mods {\n\tuse modrinth a\n\tuse modrinth iris\n\tuse modrinth c\n}\n"
    );
    let folders = "dir config {\n    dir a {\n        use modrinth b\n    }\n}\ndir mods {\n}\n";
    assert_eq!(
        edited(folders, &move_to("0/0", InsertionPoint::After(id("1")))),
        "dir config {\n}\ndir mods {\n}\ndir a {\n    use modrinth b\n}\n"
    );
    let mut for_vanilla = modrinth_addon("fresh", "Fresh", "p", "mods", release("1"));
    if let AddonSource::Modrinth(source) = &mut for_vanilla.source {
        source.loader = Some("minecraft".to_owned());
    }
    let with_a_loader = Edit::Add {
        place: into("0"),
        addon: Box::new(for_vanilla),
    };
    assert_eq!(
        edited("dir mods {\n}\n", &with_a_loader),
        "dir mods {\n\tuse modrinth fresh loader=minecraft\n}\n"
    );
    let lines = "dir mods {\n    use modrinth a\n}\nuse modrinth c\n";
    assert_eq!(
        edited(lines, &move_to("1", InsertionPoint::Before(id("0/0")))),
        "dir mods {\n    use modrinth c\n    use modrinth a\n}\n"
    );
}

#[test]
fn an_edit_that_cannot_be_written_is_refused() {
    let text = "platform minecraft version=\"1.21.1\"\ndir mods {\n\tuse modrint sodium\n\tuse modrinth create\n}\ndir config { use modrinth a; use modrinth b; }\n";
    let mut pack = pack(text);

    assert_eq!(
        pack.apply(&move_to("1", into("1/0"))),
        Err(EditError::IntoItself)
    );
    assert_eq!(
        pack.apply(&Edit::Remove { id: id("2/0") }),
        Err(EditError::SharedLine)
    );
    let breaking = pack.apply(&move_to("1/1", into("0")));
    let Err(EditError::Invalid(message)) = &breaking else {
        panic!("{breaking:?}");
    };
    assert!(!message.contains('{'), "{message}");
    assert_eq!(pack.text(), text);

    pack.apply(&add(InsertionPoint::Before(id("1/0")), None))
        .expect("a problem that only moves down is not a new one");
    pack.apply(&set("1/2", "meta:side", "client"))
        .expect("a broken file can still be edited");
    pack.apply(&Edit::Remove { id: id("1/1") }).expect("mends");
    assert!(pack.problems().is_empty());
}

#[test]
fn a_side_is_written_only_where_it_differs_and_a_folder_is_made_when_none_fits() {
    for (folder, side, written) in [
        ("", Some(Side::Server), " meta:side=server"),
        ("", Some(Side::Both), ""),
        ("", None, ""),
        (" meta:side=client", Some(Side::Client), ""),
        (" meta:side=client", Some(Side::Both), " meta:side=both"),
    ] {
        let text = format!("dir mods{folder} {{\n}}\n");
        assert_eq!(
            edited(&text, &add(into("0"), side)),
            text.replace("{\n", &format!("{{\n\tuse modrinth iris{written}\n"))
        );
    }
    let text = "dir config {\n}\ndir . meta:side=server {\n\tdir mods {\n\t}\n}\n";
    assert_eq!(
        edited(text, &add(InsertionPoint::End, Some(Side::Both))),
        format!("{text}dir mods {{\n\tuse modrinth iris\n}}\n")
    );
    assert_eq!(
        edited(text, &add(InsertionPoint::End, Some(Side::Server))),
        text.replace("\tdir mods {\n", "\tdir mods {\n\t\tuse modrinth iris\n")
    );
}

#[test]
fn changing_a_field_drops_what_no_longer_applies() {
    for (before, edit, after) in [
        (
            "platform neoforge loader=\"21.1.200\"\n",
            set("0", "platform", "fabric"),
            "platform fabric\n",
        ),
        (
            "target out type=packwiz side=client\n",
            set("0", "type", "mrpack"),
            "target out type=mrpack\n",
        ),
        (
            "target out type=packwiz\n",
            set("0", "target name", "live"),
            "target live type=packwiz\n",
        ),
        (
            "use modrinth sodium channel=beta loader=fabric\n",
            Edit::Pin {
                id: id("0"),
                release: release("1.0"),
            },
            "use modrinth sodium loader=fabric version=AbCd1234\n",
        ),
        (
            "use modrinth sodium version=AbCd1234\n",
            set("0", "channel", "beta"),
            "use modrinth sodium channel=beta\n",
        ),
        (
            "use curseforge jei channel=beta\n",
            set("0", "version", "4593548"),
            "use curseforge jei version=\"4593548\"\n",
        ),
        (
            "use modrinth sodium version=\"6.0.0\"\n",
            Edit::ClearVersion { id: id("0") },
            "use modrinth sodium\n",
        ),
        (
            "use modrinth sodium meta:optional=#true meta:on-by-default=#true\n",
            Edit::SetField {
                id: id("0"),
                name: "meta:optional".to_owned(),
                value: Some(FieldValue::YesOrNo(false)),
            },
            "use modrinth sodium meta:optional=#false\n",
        ),
        (
            "// about\nplatform paper\n",
            Edit::SetField {
                id: EntryId::of_the_pack(),
                name: "name".to_owned(),
                value: Some(FieldValue::Text("neko".to_owned())),
            },
            "meta name=neko\n// about\nplatform paper\n",
        ),
    ] {
        assert_eq!(edited(before, &edit), after, "{before:?}");
    }
}

#[test]
fn a_new_node_is_written_where_it_was_asked_for() {
    let group = "group smp {\n    platform paper // the server\n}\n";
    let added = |place, node: &str, fields: &[(&str, &str)]| {
        let fields = fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), FieldValue::Text((*value).to_owned())))
            .collect();
        let edit = Edit::AddNode {
            place,
            node: node.to_owned(),
            fields,
        };

        edited(group, &edit)
    };
    let target = [
        ("target name", "server"),
        ("path", "./out"),
        ("type", "server"),
    ];

    assert_eq!(
        added(into("0"), "target", &target),
        group.replace(
            "server\n}",
            "server\n    target server path=\"./out\" type=server\n}"
        )
    );
    assert_eq!(
        added(into("0"), "dir", &[("folder", "plugins")]),
        group.replace("server\n}", "server\n    dir plugins {\n    }\n}")
    );
    assert_eq!(
        added(
            InsertionPoint::End,
            "include",
            &[("pack format", "packwiz")]
        ),
        format!("{group}include packwiz\n")
    );
}

#[test]
fn edits_replay_onto_a_manifest_that_changed_on_disk() {
    let mut here: Box<dyn PackDocument> = Box::new(pack(COMMENTED));
    let before = here.duplicate();
    here.apply(&Edit::Remove { id: id("1/1") }).unwrap();
    assert!(before.changes().is_empty());

    let there = COMMENTED.replace("// a pack", "// their pack");
    let mut disk = pack(&there);
    disk.replay(&here.changes()).unwrap();
    assert_eq!(disk.text(), there.replace("\tuse modrinth lithium\n", ""));

    let mut clash = pack(&COMMENTED.replace("modrinth lithium", "modrinth phosphor"));
    assert!(matches!(
        clash.replay(&here.changes()),
        Err(EditError::ChangedOnDisk(_))
    ));
}

#[test]
fn what_is_already_there_and_what_a_target_gets() {
    let text = "platform minecraft version=\"1.21.1\"\nuse modrinth everywhere\ngroup pack {\n\tdir mods {\n\t\tuse modrinth both\n\t\tdir \".\" meta:side=client {\n\t\t\tuse modrinth looks\n\t\t}\n\t}\n\tgroup server {\n\t\ttarget live path=\"./live\" type=server\n\t}\n}\ngroup other {\n\tdir mods {\n\t\tuse modrinth not-ours\n\t}\n}\n";
    let pack = pack(text);
    let entries = pack.entries();
    let reached: Vec<String> = pack
        .entries_in_target(&id("2/1/0"))
        .iter()
        .map(|id| Entry::find(&entries, id).expect("listed").name)
        .collect();

    assert_eq!(reached, ["everywhere", "both"]);
    assert_eq!(
        pack.projects_present(&into("2/0"), Side::Both),
        ["everywhere", "both"]
    );
    assert_eq!(
        pack.projects_present(&into("2/0"), Side::Client),
        ["everywhere", "both", "looks"]
    );
}
