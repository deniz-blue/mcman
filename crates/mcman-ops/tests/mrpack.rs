mod common;

use common::building::build_all;
use std::{fs::File, io::Read};

use mcman_resolve::reuse::LockfileReuse;
use mcman_test_support::scratch_project::ScratchProject;

#[tokio::test]
async fn a_local_file_with_a_url_is_downloaded_by_the_mrpack() {
    let project = ScratchProject::new(
        r#"
platform minecraft version="1.21.1"
meta version="1.0.0"
dir mods {
    use file "./x.jar" url="https://example.com/x.jar" meta:side=client
    use file "./y.jar"
}
target out path="./out" type=mrpack
"#,
    );
    project.write("x.jar", "jar bytes");
    project.write("y.jar", "other jar bytes");

    build_all(&project, LockfileReuse::Prefer)
        .await
        .expect("the project builds");

    let archive = File::open(project.path("out/out.mrpack")).expect("the mrpack");
    let mut archive = zip::ZipArchive::new(archive).expect("a zip");
    let entries: Vec<String> = archive.file_names().map(str::to_owned).collect();
    let mut index = String::new();
    archive
        .by_name("modrinth.index.json")
        .expect("the index")
        .read_to_string(&mut index)
        .expect("a text file");

    assert!(index.contains("https://example.com/x.jar"), "{index}");
    assert!(index.contains(r#""fileSize": 9"#), "{index}");
    assert!(index.contains(r#""server": "unsupported""#), "{index}");
    assert!(
        !entries.iter().any(|entry| entry.ends_with("x.jar")),
        "{entries:?}"
    );
    assert!(
        entries.contains(&"overrides/mods/y.jar".to_owned()),
        "{entries:?}"
    );
}
