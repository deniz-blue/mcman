use std::collections::BTreeMap;

use mcman_edit::{
    packwiz::{PackwizContents, PackwizFolderPack, PackwizIgnore},
    Edit, EditError, EntryId, NewAddon, PackDocument, Place, Release,
};
use mcman_types::Side;

const PACK: &str = "name = \"test\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"old\"\n\n[versions]\nminecraft = \"1.21.1\"\nneoforge = \"21.1.1\"\n";
const INDEX: &str = "hash-format = \"sha256\"\n\n[[files]]\nfile = \"config/a.toml\"\nhash = \"aa\"\npreserve = true\n\n[[files]]\nfile = \"mods/create.pw.toml\"\nhash = \"bb\"\nmetafile = true\n";
const CREATE: &str = "name = \"Create\"\nfilename = \"create-6.0.0.jar\"\nside = \"both\" # both\nx-note = \"keep me\"\n\n[download]\nurl = \"https://example.com/create-6.0.0.jar\"\nhash-format = \"sha512\"\nhash = \"cc\"\n\n[update]\n[update.modrinth]\nmod-id = \"LNytGWDc\"\nversion = \"old\"\n";

fn pack() -> PackwizFolderPack {
    let files = [
        ("pack.toml", PackwizContents::Text(PACK.into())),
        ("index.toml", PackwizContents::Text(INDEX.into())),
        ("mods/create.pw.toml", PackwizContents::Text(CREATE.into())),
        ("config/a.toml", PackwizContents::Sha256("aa".into())),
    ];
    let files = BTreeMap::from(files.map(|(path, contents)| (path.to_owned(), contents)));

    PackwizFolderPack::new("/pack".into(), PackwizIgnore::new(""), files).unwrap()
}

fn id(id: &str) -> EntryId {
    EntryId(id.to_owned())
}

fn after(pack: &PackwizFolderPack, path: &str) -> Option<String> {
    pack.changes()
        .into_iter()
        .find(|change| change.path.ends_with(path))
        .and_then(|change| change.after)
}

fn release() -> Release {
    Release {
        version_id: "new".into(),
        version_number: "6.0.10".into(),
        file_name: "create-6.0.10.jar".into(),
        url: "https://example.com/create-6.0.10.jar".into(),
        sha512: "dd".into(),
    }
}

fn apply(edit: Edit) -> PackwizFolderPack {
    let mut pack = pack();
    pack.apply(&edit).unwrap();
    pack
}

#[test]
fn folders_and_names() {
    let entries = pack().entries();

    assert_eq!(entries[0].name, "config");
    assert_eq!(entries[1].children[0].name, "Create");
    assert_eq!(pack().header().loaders, ["neoforge"]);
}

#[test]
fn a_new_version_touches_only_its_values() {
    let pack = apply(Edit::SetVersion {
        id: id("mods/create.pw.toml"),
        release: release(),
    });
    let expected = CREATE
        .replace("6.0.0", "6.0.10")
        .replace("hash = \"cc\"", "hash = \"dd\"")
        .replace("\"old\"", "\"new\"");

    assert_eq!(after(&pack, "create.pw.toml"), Some(expected));
    let index = after(&pack, "index.toml").unwrap();
    assert!(index.starts_with("hash-format = \"sha256\"\n\n[[files]]\nfile = \"config/a.toml\"\nhash = \"aa\"\npreserve = true\n\n[[files]]\n"));
    assert!(!index.contains("hash = \"bb\""));
    assert!(!after(&pack, "pack.toml").unwrap().contains("\"old\""));
}

#[test]
fn a_side_keeps_the_comment() {
    let pack = apply(Edit::SetSide {
        id: id("mods/create.pw.toml"),
        side: Some(Side::Client),
    });

    assert_eq!(
        after(&pack, "create.pw.toml"),
        Some(CREATE.replace("side = \"both\"", "side = \"client\""))
    );
}

#[test]
fn removing_drops_the_file_and_its_line() {
    let pack = apply(Edit::Remove {
        id: id("mods/create.pw.toml"),
    });

    assert_eq!(after(&pack, "create.pw.toml"), None);
    assert_eq!(
        after(&pack, "index.toml").unwrap(),
        "hash-format = \"sha256\"\n\n[[files]]\nfile = \"config/a.toml\"\nhash = \"aa\"\npreserve = true\n"
    );
}

#[test]
fn moving_and_adding() {
    let moved = apply(Edit::Move {
        id: id("mods/create.pw.toml"),
        place: Place::Into(id("config/")),
    });
    assert_eq!(
        after(&moved, "config/create.pw.toml").as_deref(),
        Some(CREATE)
    );

    let added = apply(Edit::Add {
        place: Place::After(id("mods/create.pw.toml")),
        addon: NewAddon {
            project_id: "P".into(),
            slug: "appleskin".into(),
            title: "AppleSkin".into(),
            side: Some(Side::Both),
            folder: "mods",
            loader: None,
            channel: None,
            release: release(),
        },
    });
    let metafile = after(&added, "mods/appleskin.pw.toml").unwrap();
    assert!(metafile.contains("name = \"AppleSkin\""));
    assert!(metafile.contains("mod-id = \"P\""));
    let index = after(&added, "index.toml").unwrap();
    assert!(index.find("appleskin").unwrap() < index.find("create").unwrap());
}

#[test]
fn plain_files_are_view_only() {
    let edit = Edit::Remove {
        id: id("config/a.toml"),
    };

    assert_eq!(pack().apply(&edit), Err(EditError::Unsupported));
}

#[test]
fn a_copy_from_before_an_edit_changes_nothing() {
    let mut pack: Box<dyn PackDocument> = Box::new(pack());
    let before = pack.duplicate();
    pack.apply(&Edit::Remove {
        id: id("mods/create.pw.toml"),
    })
    .unwrap();

    assert_eq!(pack.changes().len(), 3);
    assert!(before.changes().is_empty());
}

#[test]
fn packwizignore_and_the_defaults() {
    let ignore = PackwizIgnore::new("tools/\n*.mmc.zip\n!.gitattributes\n");

    for ignored in [
        ".git/HEAD",
        "tools/x.py",
        "a.mmc.zip",
        "old.zip",
        "x/y.mrpack",
    ] {
        assert!(ignore.excludes(ignored), "{ignored}");
    }
    for kept in ["mods/a.pw.toml", "config/b.zip", ".gitattributes"] {
        assert!(!ignore.excludes(kept), "{kept}");
    }
}

#[test]
fn with_nothing_to_point_at_packwiz_folders_apply() {
    let added = apply(Edit::Add {
        place: Place::End,
        addon: NewAddon {
            project_id: "P".into(),
            slug: "fresh".into(),
            title: "Fresh".into(),
            side: Some(Side::Client),
            folder: "resourcepacks",
            loader: Some("minecraft".into()),
            channel: None,
            release: release(),
        },
    });

    assert!(after(&added, "resourcepacks/fresh.pw.toml").is_some());
}

#[test]
fn the_first_file_of_an_index_is_listed_as_packwiz_writes_it() {
    let files = [
        ("pack.toml", PackwizContents::Text(PACK.into())),
        (
            "index.toml",
            PackwizContents::Text("hash-format = \"sha256\"\n".into()),
        ),
    ];
    let files = BTreeMap::from(files.map(|(path, contents)| (path.to_owned(), contents)));
    let mut pack = PackwizFolderPack::new("/pack".into(), PackwizIgnore::new(""), files).unwrap();
    pack.apply(&Edit::Add {
        place: Place::End,
        addon: NewAddon {
            project_id: "P".into(),
            slug: "first".into(),
            title: "First".into(),
            side: Some(Side::Both),
            folder: "mods",
            loader: None,
            channel: None,
            release: release(),
        },
    })
    .unwrap();

    let index = after(&pack, "index.toml").unwrap();
    assert!(
        index.starts_with("hash-format = \"sha256\"\n\n[[files]]\nfile = \"mods/first.pw.toml\"\n"),
        "{index}"
    );
}

fn text_of(pack: &PackwizFolderPack, path: &str) -> String {
    after(pack, path).unwrap()
}

fn built(files: &[(&str, &str)]) -> PackwizFolderPack {
    let files = files
        .iter()
        .map(|(path, text)| (path.to_string(), PackwizContents::Text(text.to_string())))
        .collect();

    PackwizFolderPack::new("/pack".into(), PackwizIgnore::new(""), files).unwrap()
}

fn set_side(path: &str, side: Side) -> Edit {
    Edit::SetSide {
        id: id(path),
        side: Some(side),
    }
}

#[test]
fn an_index_keeps_its_comments_and_loses_a_stale_hash_format() {
    let index = "hash-format = \"sha256\"\n\n# pinned by hand\n[[files]]\nfile = \"mods/create.pw.toml\"\nhash = \"bb\" # old\nhash-format = \"sha1\"\nmetafile = true\n";
    let toml = PACK.replace("hash = \"old\"", "hash = \"old\" # of the index");
    let mut pack = built(&[
        ("pack.toml", &toml),
        ("index.toml", index),
        ("mods/create.pw.toml", CREATE),
    ]);

    pack.apply(&set_side("mods/create.pw.toml", Side::Client))
        .unwrap();

    let index = text_of(&pack, "index.toml");
    assert!(index.contains("# pinned by hand\n[[files]]"), "{index}");
    assert!(!index.contains("sha1"), "{index}");
    assert!(index.contains(" # old\n"), "{index}");
    assert!(text_of(&pack, "pack.toml").contains("# of the index"));
}

#[test]
fn a_new_side_goes_after_the_filename() {
    let metafile = CREATE.replace("side = \"both\" # both\n", "").replace(
        "name = \"Create\"\nfilename = \"create-6.0.0.jar\"\n",
        "x-first = 1\nfilename = \"create-6.0.0.jar\"\nname = \"Create\"\n",
    );
    let index = "hash-format = \"sha256\"\n";
    let mut pack = built(&[
        ("pack.toml", PACK),
        ("index.toml", index),
        ("mods/create.pw.toml", &metafile),
    ]);

    pack.apply(&set_side("mods/create.pw.toml", Side::Server))
        .unwrap();

    assert_eq!(
        text_of(&pack, "mods/create.pw.toml"),
        metafile.replace(".jar\"\nname", ".jar\"\nside = \"server\"\nname")
    );
}

#[test]
fn a_slug_with_a_slash_is_refused() {
    let mut addon = appleskin();
    addon.slug = "../../escaped".into();
    let edit = Edit::Add {
        place: Place::End,
        addon,
    };

    assert!(matches!(pack().apply(&edit), Err(EditError::Invalid(_))));
}

fn appleskin() -> NewAddon {
    NewAddon {
        project_id: "P".into(),
        slug: "appleskin".into(),
        title: "AppleSkin".into(),
        side: Some(Side::Both),
        folder: "mods",
        loader: None,
        channel: None,
        release: release(),
    }
}

#[test]
fn index_and_pack_are_written_after_the_metafiles() {
    let mut pack = pack();
    pack.apply(&Edit::Add {
        place: Place::Into(id("resourcepacks/")),
        addon: appleskin(),
    })
    .unwrap();
    let written: Vec<_> = pack
        .changes()
        .into_iter()
        .map(|change| change.path)
        .collect();

    assert_eq!(
        written,
        [
            "/pack/resourcepacks/appleskin.pw.toml",
            "/pack/index.toml",
            "/pack/pack.toml"
        ]
        .map(std::path::PathBuf::from)
    );
}

#[test]
fn edits_replayed_on_a_changed_folder_keep_what_changed_there() {
    let mut edited = pack();
    edited
        .apply(&set_side("mods/create.pw.toml", Side::Client))
        .unwrap();
    let renamed = CREATE.replace("name = \"Create\"", "name = \"Create!\"");
    let mut disk = built(&[
        ("pack.toml", PACK),
        ("index.toml", INDEX),
        ("mods/create.pw.toml", &renamed),
        ("config/new.toml", "a = 1\n"),
    ]);

    disk.replay(&edited.changes()).unwrap();

    let metafile = text_of(&disk, "mods/create.pw.toml");
    assert!(metafile.contains("Create!") && metafile.contains("\"client\""));
    assert!(text_of(&disk, "index.toml").contains("config/new.toml"));
}

#[test]
fn the_same_line_changed_on_disk_is_not_overwritten() {
    let mut edited = pack();
    edited
        .apply(&set_side("mods/create.pw.toml", Side::Client))
        .unwrap();
    let server = CREATE.replace("\"both\"", "\"server\"");
    let mut disk = built(&[
        ("pack.toml", PACK),
        ("index.toml", INDEX),
        ("mods/create.pw.toml", &server),
    ]);

    assert!(matches!(
        disk.replay(&edited.changes()),
        Err(EditError::ChangedOnDisk(_))
    ));
}

#[test]
fn windows_line_endings_stay_in_every_file_written() {
    let crlf = |text: &str| text.replace('\n', "\r\n");
    let mut pack = built(&[
        ("pack.toml", &crlf(PACK)),
        ("index.toml", &crlf(INDEX)),
        ("mods/create.pw.toml", &crlf(CREATE)),
    ]);

    pack.apply(&set_side("mods/create.pw.toml", Side::Client))
        .unwrap();

    for change in pack.changes() {
        let text = change.after.unwrap();
        assert_eq!(
            text.matches('\n').count(),
            text.matches("\r\n").count(),
            "{text:?}"
        );
    }
}
