mod common;

use common::modrinth_addon;
use mcman_edit::{
    kdl::blank_fields, kdl::KdlPack, Edit, EditError, EntryId, EntryKind, FieldValue, FileContents,
    InsertionPoint, NewAddon, PackDocument, ReleaseFile,
};
use mcman_model::addons::AddonSource;
use mcman_types::Side;

const PACK: &str = r#"// a pack
platform minecraft version="1.21.1"
platform neoforge

dir mods {
	// the factory
	use modrinth create version="6.0.0" meta:side=client // beside

	// performance
	use modrinth lithium
	use modrinth   sodium   /* odd   spacing */
}

group server {
	target server path="./server" type=server
	dir config {
		dir luckperms {
			use file "./luckperms.conf"
		}
	}
}
"#;

fn pack(text: &str) -> KdlPack {
    KdlPack::parse("mcman.kdl".into(), "test".into(), text.into()).unwrap()
}

fn id(id: &str) -> EntryId {
    EntryId(id.to_owned())
}

fn present_at(pack: &KdlPack, place: &InsertionPoint) -> Vec<String> {
    pack.projects_present(place)
        .into_iter()
        .map(|there| {
            let AddonSource::Modrinth(addon) = there.source else {
                panic!("{there:?}")
            };
            match there.meta.side {
                Some(side) => format!("{} on the {}", addon.id, side.name()),
                None => addon.id,
            }
        })
        .collect()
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

fn addon(slug: &str, loader: Option<&str>) -> NewAddon {
    let mut addon = modrinth_addon(slug, slug, "p", "mods", release("1"));
    if let AddonSource::Modrinth(source) = &mut addon.source {
        source.loader = loader.map(str::to_owned);
    }

    addon
}

fn edited(text: &str, edit: &Edit) -> String {
    let mut pack = pack(text);
    pack.apply(edit).unwrap();
    pack.text().to_owned()
}

fn add(text: &str, place: InsertionPoint) -> String {
    edited(
        text,
        &Edit::Add {
            place,
            addon: Box::new(addon("iris", None)),
        },
    )
}

#[test]
fn ids_follow_the_document() {
    let entries = pack(PACK).entries();

    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["minecraft", "neoforge", "mods", "server"]);
    assert_eq!(entries[2].id, id("2"));
    assert_eq!(entries[2].children[0].name, "create");
    assert_eq!(entries[3].children[0].name, "server");
    assert_eq!(entries[3].children[1].id, id("3/1"));
    assert_eq!(
        entries[3].children[1].children[0].children[0].name,
        "luckperms.conf"
    );
}

#[test]
fn a_line_the_model_cannot_read_still_shows() {
    let text = "platform minecraft version=\"1.21.1\"\ndir mods {\n\tuse modrint sodium\n\tusee modrinth iris\n\tuse modrinth create meta:side=sideways\n}\n";
    let pack = pack(text);
    let lines = pack.entries().remove(1).children;
    let shown: Vec<(&str, bool)> = lines
        .iter()
        .map(|line| (line.name.as_str(), line.problem.is_some()))
        .collect();

    assert_eq!(
        shown,
        [
            ("use modrint sodium", true),
            ("usee modrinth iris", true),
            ("create", true)
        ]
    );
    assert_eq!(pack.problems().len(), 3, "{:?}", pack.problems());
}

#[test]
fn a_broken_file_can_be_mended_but_not_broken_further() {
    let text = "platform minecraft version=\"1.21.1\"\ndir mods {\n\tuse modrint sodium\n\tuse modrinth create\n}\n";
    let mut pack = pack(text);

    pack.apply(&Edit::SetSide {
        id: id("1/1"),
        side: Some(Side::Client),
    })
    .unwrap();
    let again = pack.apply(&Edit::Move {
        id: id("1/1"),
        place: InsertionPoint::Into(id("0")),
    });
    assert!(matches!(again, Err(EditError::Invalid(_))), "{again:?}");

    pack.apply(&Edit::Remove { id: id("1/0") }).unwrap();
    assert!(pack.problems().is_empty());
}

#[test]
fn an_offset_names_the_innermost_entry_around_it() {
    let pack = pack(PACK);
    let at = |needle: &str| pack.entry_at(PACK.find(needle).unwrap());

    assert_eq!(at("create version"), Some(id("2/0")));
    assert_eq!(at("dir mods"), Some(id("2")));
    assert_eq!(at("platform minecraft"), Some(id("0")));
    assert_eq!(at("// a pack"), None);
}

#[test]
fn clearing_a_version_leaves_the_rest_of_the_line() {
    let cleared = edited(PACK, &Edit::ClearVersion { id: id("2/0") });

    assert_eq!(cleared, PACK.replace(" version=\"6.0.0\"", ""));
}

#[test]
fn pinning_writes_the_release_onto_the_line() {
    let release = ReleaseFile {
        version_id: "AANobbMI".to_owned(),
        version_number: "0.6.0".to_owned(),
        file_name: String::new(),
        url: String::new(),
        sha512: String::new(),
        sha1: String::new(),
        size: None,
    };
    let pinned = edited(
        PACK,
        &Edit::Pin {
            id: id("2/1"),
            release,
        },
    );

    assert_eq!(
        pinned,
        PACK.replace(
            "use modrinth lithium",
            "use modrinth lithium version=AANobbMI"
        )
    );
}

#[test]
fn removing_takes_the_comment_of_a_lone_entry_only() {
    let without_create = edited(PACK, &Edit::Remove { id: id("2/0") });
    assert_eq!(
        without_create,
        PACK.replace(
            "\t// the factory\n\tuse modrinth create version=\"6.0.0\" meta:side=client // beside\n",
            ""
        )
    );

    let without_lithium = edited(PACK, &Edit::Remove { id: id("2/1") });
    assert_eq!(
        without_lithium,
        PACK.replace("\tuse modrinth lithium\n", "")
    );
}

#[test]
fn adding_into_and_after() {
    let into = add(PACK, InsertionPoint::Into(id("2")));
    assert_eq!(
        into,
        PACK.replace("spacing */\n", "spacing */\n\tuse modrinth iris\n")
    );

    let after = add(PACK, InsertionPoint::After(id("2/0")));
    assert_eq!(
        after,
        PACK.replace("// beside\n", "// beside\n\tuse modrinth iris\n")
    );

    let deep = add(PACK, InsertionPoint::Into(id("3/1/0")));
    assert_eq!(
        deep,
        PACK.replace(".conf\"\n", ".conf\"\n\t\t\tuse modrinth iris\n")
    );

    assert_eq!(add(PACK, InsertionPoint::End), into);
}

#[test]
fn adding_keeps_spaces_and_fills_empty_blocks() {
    assert_eq!(
        add(
            "dir mods {\n    use modrinth a\n}\n",
            InsertionPoint::Into(id("0"))
        ),
        "dir mods {\n    use modrinth a\n    use modrinth iris\n}\n"
    );
    assert_eq!(
        add("dir mods {}\n", InsertionPoint::Into(id("0"))),
        "dir mods {\n\tuse modrinth iris\n}\n"
    );
    assert_eq!(
        add("dir mods // c\n", InsertionPoint::Into(id("0"))),
        "dir mods {\n\tuse modrinth iris\n} // c\n"
    );
}

#[test]
fn a_loader_is_written() {
    let text = edited(
        "dir resourcepacks {\n}\n",
        &Edit::Add {
            place: InsertionPoint::Into(id("0")),
            addon: Box::new(addon("fresh", Some("minecraft"))),
        },
    );

    assert_eq!(
        text,
        "dir resourcepacks {\n\tuse modrinth fresh loader=minecraft\n}\n"
    );
}

#[test]
fn a_moved_entry_takes_the_new_depth_and_its_comment() {
    let moved = edited(
        PACK,
        &Edit::Move {
            id: id("2/0"),
            place: InsertionPoint::Into(id("3/1/0")),
        },
    );
    let block =
        "\t// the factory\n\tuse modrinth create version=\"6.0.0\" meta:side=client // beside\n";
    let deeper = "\t\t\t// the factory\n\t\t\tuse modrinth create version=\"6.0.0\" meta:side=client // beside\n";

    assert_eq!(
        moved,
        PACK.replace(block, "")
            .replace(".conf\"\n", &format!(".conf\"\n{deeper}"))
    );
}

#[test]
fn a_block_moves_whole() {
    let moved = edited(
        PACK,
        &Edit::Move {
            id: id("3/1"),
            place: InsertionPoint::After(id("2")),
        },
    );

    assert!(moved.contains(
        "}\ndir config {\n\tdir luckperms {\n\t\tuse file \"./luckperms.conf\"\n\t}\n}\n"
    ));
}

#[test]
fn nothing_moves_into_itself() {
    let edit = Edit::Move {
        id: id("3"),
        place: InsertionPoint::Into(id("3/1")),
    };

    assert_eq!(pack(PACK).apply(&edit), Err(EditError::IntoItself));
}

#[test]
fn sides_change_in_place() {
    let set = |entry: &str, side| Edit::SetSide {
        id: id(entry),
        side,
    };

    assert_eq!(
        edited(PACK, &set("2/0", Some(Side::Server))),
        PACK.replace("meta:side=client", "meta:side=server")
    );
    assert_eq!(
        edited(PACK, &set("2/0", None)),
        PACK.replace(" meta:side=client", "")
    );
    assert_eq!(
        edited(PACK, &set("2/1", Some(Side::Client))),
        PACK.replace("lithium\n", "lithium meta:side=client\n")
    );
    assert_eq!(
        edited(PACK, &set("2", Some(Side::Both))),
        PACK.replace("dir mods {", "dir mods meta:side=both {")
    );
}

#[test]
fn a_pin_changes_and_an_unpinned_entry_is_only_resolved_again() {
    let set = |entry: &str| Edit::SetVersion {
        id: id(entry),
        release: release("6.0.10"),
    };

    assert_eq!(edited(PACK, &set("2/0")), PACK.replace("6.0.0", "6.0.10"));

    let by_id = "use modrinth a version=\"ZzZz9999\"\n";
    assert_eq!(
        edited(by_id, &set("0")),
        "use modrinth a version=\"AbCd1234\"\n"
    );

    let mut unpinned = pack(PACK);
    unpinned.apply(&set("2/1")).unwrap();
    assert!(unpinned.changes().is_empty());
    assert_eq!(unpinned.entries_to_resolve_again(), ["lithium"]);
}

#[test]
fn a_shared_line_is_left_alone() {
    let edit = Edit::Remove { id: id("0/0") };
    let mut pack = pack("dir mods { use modrinth a; use modrinth b; }\n");

    assert_eq!(pack.apply(&edit), Err(EditError::SharedLine));
}

#[test]
fn an_edit_that_breaks_the_manifest_is_refused() {
    let edit = Edit::Move {
        id: id("1"),
        place: InsertionPoint::Into(id("2")),
    };
    let mut pack = pack(PACK);

    assert!(matches!(pack.apply(&edit), Err(EditError::Invalid(_))));
    assert_eq!(pack.text(), PACK);
}

#[test]
fn present_means_wherever_the_new_entry_would_be() {
    let text = "platform minecraft version=\"1.21.1\"\ndir mods {\n\tuse modrinth common\n\tuse modrinth shader meta:side=client\n}\ngroup server {\n\tdir mods {\n\t\tuse modrinth backup\n\t}\n}\n";
    let pack = pack(text);
    let at = |place: &str| present_at(&pack, &InsertionPoint::Into(id(place)));

    assert_eq!(at("1"), ["common", "shader on the client"]);
    assert_eq!(at("2/0"), ["common", "shader on the client", "backup"]);
}

#[test]
fn a_copy_from_before_an_edit_is_the_original_file() {
    let mut pack: Box<dyn PackDocument> = Box::new(pack(PACK));
    let before = pack.duplicate();
    pack.apply(&Edit::Remove { id: id("2/0") }).unwrap();

    let before_the_edit = pack.changes()[0].before.clone();
    assert_eq!(before_the_edit, Some(FileContents::from(PACK)));
    assert!(before.changes().is_empty());
}

#[test]
fn an_added_entry_is_resolved_until_it_is_removed_again() {
    let mut pack = pack(PACK);
    let added = pack
        .apply(&Edit::Add {
            place: InsertionPoint::Into(id("2")),
            addon: Box::new(addon("iris", None)),
        })
        .unwrap()
        .unwrap();
    assert_eq!(pack.entries_to_resolve_again(), ["iris"]);

    pack.apply(&Edit::Remove { id: added }).unwrap();
    assert!(pack.entries_to_resolve_again().is_empty());
    assert_eq!(pack.text(), PACK);
}

#[test]
fn spaces_and_comments_survive_a_move_to_another_depth() {
    let text = "dir mods {\n    // why\n    use modrinth a // beside\n\n    dir extra {\n        use modrinth b\n    }\n}\n";
    let moved = edited(
        text,
        &Edit::Move {
            id: id("0/0"),
            place: InsertionPoint::Into(id("0/1")),
        },
    );

    assert_eq!(
        moved,
        "dir mods {\n\n    dir extra {\n        use modrinth b\n        // why\n        use modrinth a // beside\n    }\n}\n"
    );
}

#[test]
fn a_disabled_entry_stays_when_its_neighbour_goes() {
    let text = "dir mods {\n\tuse modrinth a\n\t// use modrinth off\n\t// why c is here\n\tuse modrinth c\n}\n";

    assert_eq!(
        edited(text, &Edit::Remove { id: id("0/1") }),
        "dir mods {\n\tuse modrinth a\n\t// use modrinth off\n}\n"
    );
}

fn without_second(block: &str) -> String {
    let text = format!("dir mods {{\n\tuse modrinth a\n\n{block}\tuse modrinth b\n}}\n");

    edited(&text, &Edit::Remove { id: id("0/1") })
}

const WITHOUT_B: &str = "dir mods {\n\tuse modrinth a\n\n}\n";

#[test]
fn a_block_comment_above_a_lone_entry_goes_with_it() {
    for comment in [
        "\t/* why */\n",
        "\t/*\n\t * why\n\t * and more\n\t */\n",
        "\t/* outer /* inner */\n\t   still outer */\n",
        "\t// first\n\t/* then\n\t*/\n\t// last\n",
        "\t/* why\n\t// */\n",
    ] {
        assert_eq!(without_second(comment), WITHOUT_B, "{comment}");
    }
}

#[test]
fn entries_commented_out_in_a_block_stay() {
    for comment in [
        "\t/* use modrinth off */\n",
        "\t/*\n\tuse modrinth off\n\t*/\n",
        "\t/*\n\t * dir extra {\n\t * }\n\t */\n",
    ] {
        assert_eq!(
            without_second(comment),
            format!("dir mods {{\n\tuse modrinth a\n\n{comment}}}\n"),
            "{comment}"
        );
    }
}

#[test]
fn a_block_comment_above_a_run_stays() {
    let text = "dir mods {\n\t/* tech\n\t   mods */\n\tuse modrinth a\n\tuse modrinth b\n}\n";

    assert_eq!(
        edited(text, &Edit::Remove { id: id("0/0") }),
        "dir mods {\n\t/* tech\n\t   mods */\n\tuse modrinth b\n}\n"
    );
}

#[test]
fn a_comment_beside_the_neighbour_stays() {
    let text = "dir mods {\n\tuse modrinth a /* mine */\n\tuse modrinth b\n}\n";

    assert_eq!(
        edited(text, &Edit::Remove { id: id("0/1") }),
        "dir mods {\n\tuse modrinth a /* mine */\n}\n"
    );
}

#[test]
fn a_moved_entry_takes_its_block_comment_to_the_new_depth() {
    let text = "dir mods {\n\t/* why\n\t   really */\n\tuse modrinth a\n\n\tdir extra {\n\t\tuse modrinth b\n\t}\n}\n";
    let moved = edited(
        text,
        &Edit::Move {
            id: id("0/0"),
            place: InsertionPoint::Into(id("0/1")),
        },
    );

    assert_eq!(
        moved,
        "dir mods {\n\n\tdir extra {\n\t\tuse modrinth b\n\t\t/* why\n\t\t   really */\n\t\tuse modrinth a\n\t}\n}\n"
    );
}

#[test]
fn windows_line_endings_stay() {
    let text = "dir mods {\r\n\tuse modrinth a\r\n}\r\n";

    assert_eq!(
        add(text, InsertionPoint::Into(id("0"))),
        "dir mods {\r\n\tuse modrinth a\r\n\tuse modrinth iris\r\n}\r\n"
    );
}

#[test]
fn edits_replayed_on_a_changed_manifest_keep_what_changed_there() {
    let mut edited_here = pack(PACK);
    edited_here.apply(&Edit::Remove { id: id("2/1") }).unwrap();
    let there = PACK.replace("// a pack", "// their pack");

    let mut disk = pack(&there);
    disk.replay(&edited_here.changes()).unwrap();
    assert_eq!(disk.text(), there.replace("\tuse modrinth lithium\n", ""));

    let mut clash = pack(&PACK.replace("modrinth lithium", "modrinth phosphor"));
    assert!(matches!(
        clash.replay(&edited_here.changes()),
        Err(EditError::ChangedOnDisk(_))
    ));
}

#[test]
fn a_refused_edit_says_why_without_dumping_the_parser() {
    let edit = Edit::Move {
        id: id("1"),
        place: InsertionPoint::Into(id("2")),
    };
    let message = pack(PACK).apply(&edit).unwrap_err().to_string();

    assert!(!message.contains('{'), "{message}");
}

fn add_with(text: &str, side: impl Into<Option<Side>>, place: InsertionPoint) -> String {
    let addon = NewAddon {
        side: side.into(),
        ..addon("iris", None)
    };

    edited(
        text,
        &Edit::Add {
            place,
            addon: Box::new(addon),
        },
    )
}

#[test]
fn a_side_is_written_when_it_differs_from_the_inherited_one() {
    let unsided = "dir mods {\n}\n";
    let client = "dir mods meta:side=client {\n}\n";

    for (text, side, written) in [
        (unsided, Some(Side::Client), " meta:side=client"),
        (unsided, Some(Side::Server), " meta:side=server"),
        (unsided, Some(Side::Both), ""),
        (unsided, None, ""),
        (client, Some(Side::Client), ""),
        (client, Some(Side::Server), " meta:side=server"),
        (client, Some(Side::Both), " meta:side=both"),
        (client, None, ""),
    ] {
        assert_eq!(
            add_with(text, side, InsertionPoint::Into(id("0"))),
            text.replace("{\n", &format!("{{\n\tuse modrinth iris{written}\n"))
        );
    }
}

#[test]
fn a_side_is_inherited_through_nested_directories() {
    let text = "dir . meta:side=server {\n\tdir mods {\n\t\tuse modrinth a\n\t}\n}\n";

    assert_eq!(
        add_with(text, Side::Server, InsertionPoint::After(id("0/0/0"))),
        text.replace(
            "use modrinth a\n",
            "use modrinth a\n\t\tuse modrinth iris\n"
        )
    );
}

#[test]
fn a_folder_is_made_when_the_pack_has_none_that_fits() {
    let text = "dir config {\n}\ndir . meta:side=server {\n\tdir mods {\n\t}\n}\ngroup extra {\n\tdir mods {\n\t}\n}\n";

    assert_eq!(
        add_with(text, Side::Both, InsertionPoint::End),
        format!("{text}dir mods {{\n\tuse modrinth iris\n}}\n")
    );
    assert_eq!(
        add_with(text, Side::Server, InsertionPoint::End),
        text.replacen("\tdir mods {\n", "\tdir mods {\n\t\tuse modrinth iris\n", 1)
    );
}

#[test]
fn a_side_already_there_counts_for_a_one_sided_addition() {
    let text =
        "dir mods {\n}\ndir . meta:side=client {\n\tdir mods {\n\t\tuse modrinth sodium\n\t}\n}\n";
    let pack = pack(text);

    assert_eq!(
        present_at(&pack, &InsertionPoint::End),
        ["sodium on the client"]
    );
}

#[test]
fn an_entry_of_the_section_counts_as_there_for_a_mod_of_both_sides() {
    let pack = pack("dir mods meta:side=client {\n\tuse modrinth minimap\n}\n");

    assert_eq!(
        present_at(&pack, &InsertionPoint::Into(id("0"))),
        ["minimap"]
    );
}

fn fields_of(line: &str) -> Vec<(String, Option<String>)> {
    let pack = pack(&format!("platform minecraft version=\"1.21.1\"\n{line}\n"));

    pack.entries()[1]
        .fields
        .iter()
        .map(|field| (field.name.clone(), field.value.clone()))
        .collect()
}

#[test]
fn a_line_lists_the_fields_its_source_has() {
    let github = fields_of("use github \"a/b\" tag=\"v1\" asset=\"*.jar\"");
    assert_eq!(github, [("asset".to_owned(), Some("*.jar".to_owned()))]);

    let download = fields_of("use download \"https://example.com/a.jar\"");
    let names: Vec<&str> = download.iter().map(|(name, _)| name.as_str()).collect();
    assert!(names.contains(&"path"), "{names:?}");
    assert!(download.iter().all(|(_, value)| value.is_none()));

    let file = fields_of("use file \"./a.toml\"");
    let names: Vec<&str> = file.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["path", "url"]);
}

#[test]
fn a_path_left_out_has_the_name_of_the_file() {
    let defaults = |line: &str| {
        let pack = pack(&format!("platform minecraft version=\"1.21.1\"\n{line}\n"));
        let fields = pack.entries()[1].fields.clone();

        fields.into_iter().find(|field| field.name == "path")
    };
    let download = defaults("use download \"https://example.com/a.jar\"").unwrap();
    assert_eq!(download.default.as_deref(), Some("a.jar"));

    let file = defaults("use file \"./configs/a.toml\"").unwrap();
    assert_eq!(file.default.as_deref(), Some("a.toml"));
}

#[test]
fn a_file_without_a_path_is_named_by_its_line() {
    let pack = pack("platform minecraft version=\"1.21.1\"\nuse file\n");

    assert_eq!(pack.entries()[1].name, "use file");
}

#[test]
fn a_field_is_set_and_cleared_on_its_line() {
    let line = "platform minecraft version=\"1.21.1\"\nuse github \"a/b\" tag=\"v1\"\n";
    let set = |text: &str, name: &str, value| {
        edited(
            text,
            &Edit::SetField {
                id: id("1"),
                name: name.to_owned(),
                value,
            },
        )
    };

    let text = set(line, "asset", Some(FieldValue::Text("*-all.jar".into())));
    assert!(text.ends_with("tag=\"v1\" asset=*-all.jar\n"), "{text}");
    assert_eq!(set(&text, "asset", None), line);

    let kept = set(line, "meta:overwrite", Some(FieldValue::YesOrNo(false)));
    assert!(kept.contains("meta:overwrite=#false"), "{kept}");
}

const EVERY_NODE: &str = r#"meta name="neko" version="1.0"
platform minecraft version="1.21.1"
platform neoforge loader="21.1.200"
include packwiz "base/pack.toml"
dir mods meta:side=client {
	use modrinth sodium
}
package "built" {
	use git "https://example.com/a.git"
	build {
		execute "make all"
	}
	select "out.jar"
}
group server {
	meta name="neko-server"
	target server path="./server" type=server
	nonsense here
}
"#;

fn names_below(entries: &[mcman_edit::Entry]) -> Vec<String> {
    entries
        .iter()
        .flat_map(|entry| std::iter::once(entry.name.clone()).chain(names_below(&entry.children)))
        .collect()
}

#[test]
fn every_node_is_listed_and_the_packs_meta_is_the_pack_row() {
    let pack = pack(EVERY_NODE);

    assert_eq!(
        names_below(&pack.entries()),
        [
            "minecraft",
            "neoforge",
            "base/pack.toml",
            "mods",
            "sodium",
            "built",
            "https://example.com/a.git",
            "build",
            "make all",
            "out.jar",
            "server",
            "meta",
            "server",
            "nonsense here",
        ]
    );
    assert_eq!(pack.pack_entry().name, "neko");
    assert_eq!(pack.pack_entry().version.as_deref(), Some("1.0"));
}

fn set(text: &str, node: &str, name: &str, value: &str) -> String {
    let mut pack = pack(text);
    let at = pack.entry_at(text.find(node).unwrap()).unwrap();
    let value = (!value.is_empty()).then(|| FieldValue::Text(value.to_owned()));
    pack.apply(&Edit::SetField {
        id: at,
        name: name.to_owned(),
        value,
    })
    .unwrap();

    pack.text().to_owned()
}

#[test]
fn an_argument_is_written_where_it_was() {
    let renamed = set(EVERY_NODE, "target server", "target name", "live");
    assert_eq!(
        renamed,
        EVERY_NODE.replace("target server path", "target live path")
    );

    let labelled = set("group {\n}\n", "group", "label", "my group");
    assert_eq!(labelled, "group \"my group\" {\n}\n");

    let command = set(EVERY_NODE, "execute", "command", "make jar");
    assert_eq!(command, EVERY_NODE.replace("\"make all\"", "\"make jar\""));
}

#[test]
fn another_platform_drops_the_version_of_the_old_one() {
    let changed = set(EVERY_NODE, "platform neoforge", "platform", "fabric");

    assert_eq!(
        changed,
        EVERY_NODE.replace("neoforge loader=\"21.1.200\"", "fabric")
    );
}

#[test]
fn another_type_of_target_drops_what_only_the_old_one_had() {
    let text = "platform minecraft version=\"1.21.1\"\ntarget out type=packwiz side=client\n";
    let changed = set(text, "target out", "type", "mrpack");

    assert_eq!(
        changed,
        "platform minecraft version=\"1.21.1\"\ntarget out type=mrpack\n"
    );
}

#[test]
fn a_pack_without_meta_gets_one_when_it_is_named() {
    let mut pack = pack("// about\nplatform minecraft version=\"1.21.1\"\n");
    pack.apply(&Edit::SetField {
        id: EntryId::of_the_pack(),
        name: "name".into(),
        value: Some(FieldValue::Text("neko".into())),
    })
    .unwrap();

    assert_eq!(
        pack.text(),
        "meta name=neko\n// about\nplatform minecraft version=\"1.21.1\"\n"
    );
}

#[test]
fn every_node_has_the_fields_the_model_describes() {
    let pack = pack(EVERY_NODE);
    let entries = pack.entries();
    let fields = |index: usize| -> Vec<&str> {
        entries[index]
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect()
    };

    assert_eq!(fields(0), ["platform", "version"]);
    assert_eq!(fields(2)[..2], ["pack format", "pack location"]);
    assert_eq!(
        fields(3),
        ["folder", "meta:side", "meta:overwrite", "meta:optional"]
    );
    assert_eq!(
        fields(4),
        [
            "package name",
            "meta:side",
            "meta:overwrite",
            "meta:optional"
        ]
    );
    assert_eq!(fields(5), ["label"]);
}

#[test]
fn a_line_knows_the_platforms_and_targets_it_is_for() {
    let text = r#"platform minecraft version="1.21.1"
use modrinth everywhere
group server {
    platform paper
    dir plugins {
        use modrinth luckperms
    }
    target smp type=server
}
group client {
    platform neoforge
    target pack type=client
}
"#;
    let entries = pack(text).entries();
    let plugin = &entries[2].children[1].children[0];
    let here = plugin.header_here.as_deref().expect("inside a group");
    let targets: Vec<&str> = here.targets.iter().map(|t| t.name.as_str()).collect();

    assert_eq!(here.minecraft.as_deref(), Some("1.21.1"));
    assert!(here.loaders.iter().any(|loader| loader == "paper"));
    assert!(!here.loaders.iter().any(|loader| loader == "neoforge"));
    assert_eq!(targets, ["smp"]);
    assert_eq!(entries[1].header_here, None, "outside every group");
}

fn added_node(text: &str, place: InsertionPoint, node: &str, fields: &[(&str, &str)]) -> String {
    let fields = fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), FieldValue::Text((*value).to_owned())))
        .collect();

    edited(
        text,
        &Edit::AddNode {
            place,
            node: node.to_owned(),
            fields,
        },
    )
}

const ONE_GROUP: &str =
    "platform minecraft version=\"1.21.1\"\ngroup smp {\n    platform paper // the server\n}\n";

#[test]
fn a_new_node_is_written_where_it_was_asked_for() {
    let target = added_node(
        ONE_GROUP,
        InsertionPoint::Into(id("1")),
        "target",
        &[
            ("target name", "server"),
            ("path", "./build/server"),
            ("type", "server"),
        ],
    );
    assert_eq!(
        target,
        ONE_GROUP.replace(
            "// the server\n",
            "// the server\n    target server path=\"./build/server\" type=server\n"
        )
    );

    let folder = added_node(
        ONE_GROUP,
        InsertionPoint::Into(id("1")),
        "dir",
        &[("folder", "plugins")],
    );
    assert!(folder.contains("    dir plugins {\n    }\n}"), "{folder}");

    let platform = added_node(
        ONE_GROUP,
        InsertionPoint::After(id("0")),
        "platform",
        &[("platform", "fabric")],
    );
    assert!(platform.starts_with("platform minecraft version=\"1.21.1\"\nplatform fabric\n"));

    let include = added_node(
        ONE_GROUP,
        InsertionPoint::End,
        "include",
        &[("pack format", "packwiz")],
    );
    assert!(include.ends_with("}\ninclude packwiz\n"), "{include}");
}

#[test]
fn blank_fields_start_with_what_the_node_is_named_by() {
    let first = |node: &str| blank_fields(node).first().map(|field| field.name.clone());

    assert_eq!(first("target").as_deref(), Some("target name"));
    assert_eq!(first("platform").as_deref(), Some("platform"));
    assert_eq!(first("include").as_deref(), Some("pack format"));
    assert_eq!(first("dir").as_deref(), Some("folder"));
}

#[test]
fn a_line_moves_before_another_with_its_indent() {
    let text =
        "dir mods {\n    use modrinth a\n    use modrinth b // the second\n}\nuse modrinth c\n";
    let moved = edited(
        text,
        &Edit::Move {
            id: id("1"),
            place: InsertionPoint::Before(id("0/0")),
        },
    );
    assert_eq!(
        moved,
        "dir mods {\n    use modrinth c\n    use modrinth a\n    use modrinth b // the second\n}\n"
    );
}

#[test]
fn a_target_gets_what_its_groups_give_it_on_its_side() {
    let text = "platform minecraft version=\"1.21.1\"\nuse modrinth everywhere\ngroup pack {\n\tdir mods {\n\t\tuse modrinth both\n\t\tdir \".\" meta:side=client {\n\t\t\tuse modrinth looks\n\t\t}\n\t}\n\tgroup server {\n\t\ttarget live path=\"./live\" type=server\n\t}\n}\ngroup other {\n\tuse modrinth not-ours\n}\n";
    let pack = pack(text);
    let slug = |id: &EntryId| {
        mcman_edit::Entry::find(&pack.entries(), id)
            .unwrap()
            .name
            .clone()
    };

    let reached: Vec<String> = pack
        .entries_in_target(&id("2/1/0"))
        .iter()
        .map(slug)
        .collect();

    assert_eq!(reached, ["everywhere", "both"]);
}

#[test]
fn a_block_on_one_line_opens_when_it_changes() {
    let pack = "dir mods { use modrinth a }\ndir config { use modrinth b; }\n";

    assert_eq!(
        add(pack, InsertionPoint::Into(id("0"))),
        "dir mods {\n\tuse modrinth a\n\tuse modrinth iris\n}\ndir config { use modrinth b; }\n"
    );
    assert_eq!(
        add(pack, InsertionPoint::Before(id("0/0"))),
        "dir mods {\n\tuse modrinth iris\n\tuse modrinth a\n}\ndir config { use modrinth b; }\n"
    );
    assert_eq!(
        edited(
            pack,
            &Edit::Move {
                id: id("1/0"),
                place: InsertionPoint::Into(id("0"))
            }
        ),
        "dir mods {\n\tuse modrinth a\n\tuse modrinth b\n}\ndir config {\n}\n"
    );
}

#[test]
fn the_lines_of_an_include_block_are_what_they_say() {
    let pack = pack("include mrpack {\n    use modrinth season\n    exclude modrinth sodium\n}\n");

    let include = &pack.entries()[0];
    let inside: Vec<(EntryKind, &str)> = include
        .children
        .iter()
        .map(|entry| (entry.kind, entry.name.as_str()))
        .collect();

    assert_eq!(
        inside,
        [
            (EntryKind::Addon, "season"),
            (EntryKind::Exclude, "exclude modrinth sodium"),
        ]
    );
}

#[test]
fn a_problem_is_on_the_line_it_starts() {
    let manifest = pack("platform minecraft version=\"1.21.1\"\nplatfrom paper\n");

    let problem = manifest.problems()[0].to_string();

    assert!(problem.starts_with("line 2: "), "{problem}");
}

#[test]
fn a_problem_that_only_moved_down_is_not_a_new_one() {
    let before = pack("platform minecraft version=\"1.21.1\"\nplatfrom paper\n");
    let after = pack("platform minecraft version=\"1.21.1\"\n\n\nplatfrom paper\n");

    let introduced = mcman_edit::introduced_problems(before.problems(), after.problems());

    assert!(introduced.is_empty());
}

#[test]
fn a_choice_of_an_optional_entry_needs_it_to_be_optional() {
    let pack = pack(
        "platform minecraft version=\"1.21.1\"\nuse modrinth sodium meta:on-by-default=#true\n",
    );
    let problems: Vec<String> = pack.problems().iter().map(ToString::to_string).collect();

    assert_eq!(
        problems,
        ["line 2: `meta:on-by-default` needs `meta:optional=#true`"]
    );
}

#[test]
fn an_entry_that_stops_being_optional_loses_the_choices_of_an_optional_one() {
    let text = "platform minecraft version=\"1.21.1\"\nuse modrinth sodium meta:optional=#true meta:on-by-default=#true meta:optional-description=faster\n";

    let edited = edited(
        text,
        &Edit::SetField {
            id: id("1"),
            name: "meta:optional".to_owned(),
            value: Some(FieldValue::YesOrNo(false)),
        },
    );

    assert_eq!(
        edited,
        "platform minecraft version=\"1.21.1\"\nuse modrinth sodium meta:optional=#false\n"
    );
}

#[test]
fn pinning_a_release_takes_the_channel_out() {
    let pinned = edited(
        "use modrinth sodium channel=beta loader=fabric\n",
        &Edit::Pin {
            id: id("0"),
            release: release("1.0"),
        },
    );

    assert_eq!(
        pinned,
        "use modrinth sodium loader=fabric version=AbCd1234\n"
    );
}

#[test]
fn choosing_a_channel_takes_the_version_out() {
    let chosen = edited(
        "use modrinth sodium version=AbCd1234 loader=fabric\n",
        &Edit::SetField {
            id: id("0"),
            name: "channel".to_owned(),
            value: Some(FieldValue::Text("beta".to_owned())),
        },
    );

    assert_eq!(chosen, "use modrinth sodium loader=fabric channel=beta\n");
}

#[test]
fn writing_a_version_takes_the_channel_out() {
    let written = edited(
        "use curseforge jei channel=beta\n",
        &Edit::SetField {
            id: id("0"),
            name: "version".to_owned(),
            value: Some(FieldValue::Text("4593548".to_owned())),
        },
    );

    assert_eq!(written, "use curseforge jei version=\"4593548\"\n");
}
