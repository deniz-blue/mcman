use mcman_model::manifest::{Manifest, ReadManifest};

fn addon_names(read: &ReadManifest) -> Vec<String> {
    read.manifest
        .root
        .directories
        .iter()
        .flat_map(|directory| &directory.addons)
        .map(|addon| addon.source.name())
        .collect()
}

fn pointed_at<'a>(text: &'a str, read: &ReadManifest) -> Vec<&'a str> {
    read.errors
        .iter()
        .map(|error| &text[error.at.offset()..error.at.offset() + error.at.len()])
        .collect()
}

#[test]
fn a_whole_manifest_reads_without_errors() {
    let text = "platform minecraft version=\"1.21.1\"\ndir mods meta:side=client {\n    use modrinth sodium\n}\n";
    let read = Manifest::read_text(text);

    assert!(read.errors.is_empty(), "{:?}", read.errors);
    assert_eq!(addon_names(&read), ["sodium"]);
}

#[test]
fn every_wrong_line_is_reported_and_the_others_are_kept() {
    let text = "bogus\nuse nowhere thing\nuse modrinth\nuse modrinth sodium colour=red\n";
    let read = Manifest::read_text(text);

    assert_eq!(read.errors.len(), 4, "{:?}", read.errors);
    assert!(addon_names(&read).contains(&"sodium".to_owned()));
}

#[test]
fn a_block_still_open_keeps_what_is_in_it() {
    let text = "dir mods {\n    use modrinth sodium\n    use modrinth cre";
    let read = Manifest::read_text(text);

    assert!(!read.errors.is_empty());
    assert_eq!(addon_names(&read), ["sodium", "cre"]);
}

#[test]
fn a_property_without_a_value_does_not_hide_the_rest() {
    let text = "use modrinth sodium version=\nuse modrinth lithium\n";
    let read = Manifest::read_text(text);

    assert_eq!(read.errors.len(), 1, "{:?}", read.errors);
    assert_eq!(addon_names(&read), ["sodium", "lithium"]);
}

#[test]
fn an_unfinished_string_does_not_hide_the_rest() {
    let text = "use modrinth \"sod\nuse modrinth lithium\n";
    let read = Manifest::read_text(text);

    assert!(!read.errors.is_empty());
    assert!(addon_names(&read).contains(&"lithium".to_owned()));
}

#[test]
fn error_spans_are_bytes_of_the_written_text() {
    for text in [
        "// ünïcödé 🎉\r\n\tuse nowhere thing\r\n",
        "group \"büro\" {\n\t/* 🎉 */ use nowhere thing\n}\n",
    ] {
        let read = Manifest::read_text(text);
        let pointed = pointed_at(text, &read);

        assert!(
            pointed.iter().any(|at| at.starts_with("use nowhere")),
            "{pointed:?}"
        );
    }
}

#[test]
fn entries_keep_the_span_of_their_node() {
    let text = "dir mods {\n    use modrinth sodium\n}\n";
    let read = Manifest::read_text(text);
    let directory = &read.manifest.root.directories[0];
    let addon = &directory.addons[0];
    let written = &text[addon.span.offset()..addon.span.offset() + addon.span.len()];

    assert_eq!(written.trim(), "use modrinth sodium");
    assert!(text[directory.span.offset()..].starts_with("dir mods"));
}

#[test]
fn a_misspelt_name_is_met_with_the_closest_one() {
    let messages = |text| {
        Manifest::read_text(text)
            .errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<_>>()
    };

    assert_eq!(
        messages("use modrint sodium\n"),
        ["unknown source `modrint`, did you mean `modrinth`?"]
    );
    assert_eq!(
        messages("use modrinth sodium verson=1\n"),
        ["unexpected property `verson`, did you mean `version`?"]
    );
    assert_eq!(
        messages("dirr mods {}\n"),
        ["unexpected node `dirr`, did you mean `dir`?"]
    );
}

#[test]
fn a_loader_is_used_as_a_server_or_as_a_client() {
    for loader in ["fabric", "neoforge", "forge"] {
        let read = Manifest::read_text(&format!("use {loader}\n"));
        let messages: Vec<_> = read.errors.iter().map(|error| &error.message).collect();

        assert_eq!(
            messages,
            [&format!(
                "write `use {loader} server` or `use {loader} client`"
            )]
        );
    }
}

#[test]
fn only_a_fabric_server_has_an_installer_to_pick() {
    let read = Manifest::read_text("use fabric client installer=\"1.0.1\"\n");
    let messages: Vec<_> = read.errors.iter().map(|error| &error.message).collect();

    assert_eq!(messages, ["`installer` is only for `server`"]);
}
