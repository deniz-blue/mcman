use std::path::Path;

use mcman_io::checksum::ChecksumAlgorithm;
use mcman_ops::{
    convert::pack_file::pack_at,
    editing::{open::open_pack, save_as::save_as},
};
use mcman_output::TaskReporter;
use mcman_test_support::scratch_project::ScratchProject;

#[tokio::test]
async fn a_pack_opened_by_its_file_name_alone_can_be_saved_as() {
    let project = ScratchProject::new("");
    let index = "hash-format = \"sha256\"\n";
    let pack = format!(
        "name = \"P\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"{}\"\n[versions]\nminecraft = \"1.21.1\"\n",
        ChecksumAlgorithm::Sha256.digest(index.as_bytes())
    );
    project.write("index.toml", index);
    project.write("pack.toml", &pack);
    let context = project.context().await;
    std::env::set_current_dir(project.path("")).expect("moves into the pack");
    let open = open_pack(pack_at(Path::new("pack.toml")).expect("a pack")).expect("opens");

    save_as(
        &context,
        &open.file,
        open.document.as_ref(),
        Path::new("copy/pack.toml"),
        &TaskReporter::silent(),
    )
    .await
    .expect("saves a copy");

    assert_eq!(project.read("copy/pack.toml"), pack);
}
