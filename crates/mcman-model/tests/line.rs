use mcman_kdl::{KdlDocument, KdlNode};
use mcman_model::{addons::AddonMeta, manifest::Line};

fn node(text: &str) -> KdlNode {
    let document: KdlDocument = text.parse().unwrap();

    document.nodes()[0].clone()
}

#[test]
fn a_folder_is_read_as_written() {
    let line = Line::read(&node(
        "dir \"mods/client\" meta:side=client { use modrinth sodium }",
    ));
    let Some(Line::Directory { path, meta }) = line else {
        panic!("{line:?}");
    };

    assert_eq!(path.to_string(), "mods/client");
    assert_eq!(
        meta.to_string(),
        format!("{}=client", AddonMeta::SIDE_PROPERTY)
    );
}

#[test]
fn every_kind_of_line_is_told_apart() {
    let read = |text| Line::read(&node(text));

    assert_eq!(
        read("group \"extras\" { use modrinth sodium }"),
        Some(Line::Group(Some("extras".to_owned())))
    );
    assert!(matches!(read("use modrinth sodium"), Some(Line::Use(_))));
    assert!(matches!(
        read("include mrpack base.mrpack"),
        Some(Line::Include(_))
    ));
    assert!(matches!(
        read("platform minecraft \"1.21.1\""),
        Some(Line::Platform(_))
    ));
    assert!(matches!(
        read("target server type=server"),
        Some(Line::Target(_))
    ));
    assert!(matches!(
        read("package fixes { use file a.txt }"),
        Some(Line::Package(_))
    ));
    assert!(matches!(read("meta author=someone"), Some(Line::Meta(_))));
    assert!(matches!(read("meta"), Some(Line::Meta(_))));
}

#[test]
fn what_cannot_be_read_is_no_line() {
    let read = |text| Line::read(&node(text));

    assert_eq!(read("modrinth sodium"), None);
    assert_eq!(read("use nowhere sodium"), None);
    assert_eq!(read("include nowhere base"), None);
}
