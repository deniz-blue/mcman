use mcman_model::manifest::{Directory, Manifest};

fn read(text: &str) -> Manifest {
    let read = Manifest::read_text(text);

    assert!(read.errors.is_empty(), "{text}\n{:?}", read.errors);
    read.manifest
}

#[test]
fn a_side_every_entry_has_is_written_once_above_the_directories() {
    let manifest = read(
        "dir mods {\n    use modrinth sodium meta:side=client\n    use modrinth iris meta:side=client\n}\ndir plugins {\n    use modrinth chunky meta:side=server\n}\n",
    );
    let text = manifest.to_string();

    assert_eq!(
        text,
        "meta\n\ndir . meta:side=client {\n    dir mods {\n        use modrinth sodium\n        use modrinth iris\n    }\n}\n\ndir . meta:side=server {\n    dir plugins {\n        use modrinth chunky\n    }\n}\n"
    );
    assert_eq!(read(&text), manifest);
}

#[test]
fn entries_of_different_sides_keep_their_own() {
    let manifest = read(
        "dir mods {\n    use modrinth sodium meta:side=client\n    use modrinth chunky meta:side=server\n    use modrinth lithium\n}\n",
    );
    let text = manifest.to_string();

    assert!(!text.contains("dir ."), "{text}");
    assert!(
        text.contains("use modrinth sodium meta:side=client"),
        "{text}"
    );
    assert!(
        text.contains("use modrinth chunky meta:side=server"),
        "{text}"
    );
    assert_eq!(read(&text), manifest);
}

#[test]
fn an_empty_directory_is_not_written_as_reading_drops_it() {
    let manifest = read("dir mods {\n    use modrinth sodium\n}\n");
    let mut with_an_empty_one = manifest.clone();
    with_an_empty_one
        .root
        .directories
        .push(Directory::default().into());
    let text = with_an_empty_one.to_string();

    assert_eq!(text, manifest.to_string());
    assert_eq!(read(&text), manifest);
}

#[test]
fn every_kind_of_line_is_read_back() {
    let manifest = read(
        "meta name=\"Pack\" author=someone version=\"1.0\" description=\"words\" unsup=\"1.0.0\" extra=more\nplatform minecraft version=\"1.21.1\"\ninclude mrpack \"base.mrpack\"\ndir mods {\n    use modrinth sodium\n}\nuse modrinth lithium meta:side=client\ngroup servers {\n    meta name=\"Server\"\n    dir plugins {\n        use modrinth chunky\n    }\n    target server type=server\n}\ntarget pack path=\"./out/pack\" type=packwiz\n",
    );
    let text = manifest.to_string();

    assert!(
        text.starts_with(
            "meta name=Pack author=someone version=\"1.0\" description=words unsup=\"1.0.0\" extra=more\n"
        ),
        "{text}"
    );
    assert_eq!(read(&text), manifest);
}
