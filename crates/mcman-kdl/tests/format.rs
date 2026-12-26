use mcman_kdl::{format, parse_recovering, FormatError};

fn formats(written: &str, expected: &str) {
    let formatted = format(written).expect("the text is KDL");
    assert_eq!(formatted, expected);
    assert_eq!(format(&formatted).expect("still KDL"), expected);
}

#[test]
fn indentation_and_spacing_are_made_the_same_everywhere() {
    formats(
        "meta name=\"neko\"   version=\"1.0.0\"\nplatform    minecraft version = \"1.21.1\"\ndir mods{\n  use modrinth sodium\n        use modrinth iris\n }\n",
        "meta name=neko version=\"1.0.0\"\nplatform minecraft version=\"1.21.1\"\ndir mods {\n    use modrinth sodium\n    use modrinth iris\n}\n",
    );
}

#[test]
fn every_comment_stays_where_it_was_written() {
    formats(
        "// top\n\n/* block */\ndir mods {   // why\n    use modrinth sodium   // keep me   \n      // own line\n    /-  use modrinth iris\n    use /* inline */ modrinth lithium\n}  // after the block\n// last",
        "// top\n\n/* block */\ndir mods { // why\n    use modrinth sodium // keep me\n    // own line\n    /-use modrinth iris\n    use /* inline */ modrinth lithium\n} // after the block\n// last\n",
    );
    formats(
        "/-dir old {\nuse modrinth x // gone\n}\ndir new { /* nothing yet */ }\n",
        "/-dir old {\n    use modrinth x // gone\n}\ndir new {\n    /* nothing yet */\n}\n",
    );
}

#[test]
fn a_comment_after_a_slashdash_keeps_its_space() {
    formats(
        "/- // why\nold\nnew /- /* a */ 1 /- b=2\n",
        "/- // why\nold\nnew /- /* a */ 1 /-b=2\n",
    );
}

#[test]
fn blank_lines_are_kept_and_never_doubled() {
    formats(
        "\n\n\na\n\n\n\nb {\n\n\n    c\n\n\n}\n\n\n",
        "a\n\nb {\n\n    c\n\n}\n",
    );
    formats("", "");
    formats("\n \n", "");
}

#[test]
fn each_node_gets_its_own_line_and_an_empty_block_stays_short() {
    formats(
        "dir mods { use modrinth a; use modrinth b; }; dir config {}\ndir world {\n\n}\na; // why\n",
        "dir mods {\n    use modrinth a\n    use modrinth b\n}\ndir config {}\ndir world {}\na // why\n",
    );
}

#[test]
fn quotes_are_only_kept_where_they_are_needed() {
    formats(
        "use folder \"files\"\nuse file \"./a b.conf\"\nuse \"modrinth\" \"sodium\" version=\"1.0\"\n\"odd name\" \"true\" \"null\" \"\" \"-1\" \".5\" \"a=b\" \"#x\"\nraw #\"plain\"# #\"a\\d\"# \"\\u{41}\"\n",
        "use folder files\nuse file \"./a b.conf\"\nuse modrinth sodium version=\"1.0\"\n\"odd name\" \"true\" \"null\" \"\" \"-1\" \".5\" \"a=b\" \"#x\"\nraw plain #\"a\\d\"# A\n",
    );
}

#[test]
fn numbers_and_keywords_are_written_as_they_were() {
    formats(
        "a 0x1F 1_000 1.5e+3 #true #null -2\n",
        "a 0x1F 1_000 1.5e+3 #true #null -2\n",
    );
}

#[test]
fn type_annotations_stick_to_what_they_describe() {
    formats("(t)a ( u8 ) 1 key=(u8) 2\n", "(t)a (u8)1 key=(u8)2\n");
}

#[test]
fn a_string_of_several_lines_is_left_alone() {
    formats(
        "target server {\nexecute \"\"\"\n  echo { a; b }\n    // not a comment\n  \"\"\"\n}\n",
        "target server {\n    execute \"\"\"\n  echo { a; b }\n    // not a comment\n  \"\"\"\n}\n",
    );
}

#[test]
fn a_continued_line_is_indented_once_more() {
    formats(
        "dir mods {\nuse modrinth sodium \\\nversion=abc // c\nuse modrinth a   \\ // why\n            version=b\nuse modrinth c\n}\n",
        "dir mods {\n    use modrinth sodium \\\n        version=abc // c\n    use modrinth a \\ // why\n        version=b\n    use modrinth c\n}\n",
    );
}

#[test]
fn a_file_indented_with_tabs_keeps_tabs() {
    formats(
        "a {\n\tb\n\t  c {\n d\n}\n}\n",
        "a {\n\tb\n\tc {\n\t\td\n\t}\n}\n",
    );
}

#[test]
fn line_endings_and_a_byte_order_mark_are_kept() {
    formats("a{\r\nb   // c\r\n}\r\n", "a {\r\n    b // c\r\n}\r\n");
    formats("\u{feff}a   b\n", "\u{feff}a b\n");
}

#[test]
fn text_that_is_not_kdl_is_refused() {
    assert!(matches!(format("a {\n"), Err(FormatError::Syntax(_))));
}

#[test]
fn a_block_written_on_one_line_with_one_node_stays_there() {
    formats(
        "dir mods   {use modrinth lithium;}\ndir a{ b c=1 }\ndir two { x; y }\ndir nested { a {} }\ndir broken {\n x }\ndir remark { x /* why */ }\n",
        "dir mods { use modrinth lithium }\ndir a { b c=1 }\ndir two {\n    x\n    y\n}\ndir nested {\n    a {}\n}\ndir broken {\n    x\n}\ndir remark {\n    x /* why */\n}\n",
    );
}

#[test]
fn a_string_carried_over_a_line_by_a_backslash_is_not_reported_as_open() {
    let recovered = parse_recovering("meta description=\"one \\\n    two\"\n}\n");

    let messages: Vec<&str> = recovered
        .errors
        .iter()
        .map(|error| error.message.as_str())
        .collect();
    assert_eq!(messages, ["this `}` closes no block"]);
}
