use mcman_modpack::packwiz::PackwizCurseForgeDownload;

#[test]
fn a_hash_format_mcman_cannot_check_is_written_back_as_it_was() {
    let written = "hash-format = \"murmur2\"\nhash = \"123\"\nmode = \"metadata:curseforge\"\n";

    let read: PackwizCurseForgeDownload = toml::from_str(written).unwrap();

    assert_eq!(toml::to_string(&read).unwrap(), written);
}
