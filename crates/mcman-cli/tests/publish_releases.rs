mod common;

use tempfile::TempDir;

#[test]
fn a_release_is_refused_before_building_when_it_cannot_work() {
    let project = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        "use file \"./options.txt\"\ntarget smp path=\"./smp\" type=server\ntarget pack path=\"./out\" type=mrpack\n",
    );
    write("options.txt", "fov:90");
    let publish = |arguments: &[&str]| {
        let output = common::mcman(project.path(), |command| {
            command.arg("publish").args(arguments);
        });
        assert!(!output.status.success());

        String::from_utf8_lossy(&output.stderr).into_owned()
    };

    let a_server_folder = publish(&["smp", "modrinth:neko", "--yes"]);
    let no_token = publish(&["pack", "modrinth:neko", "--yes"]);
    let channel_to_a_server = publish(&["smp", "ssh://host/srv", "--yes", "--channel", "beta"]);

    assert!(a_server_folder.contains("`mrpack`"), "{a_server_folder}");
    assert!(no_token.contains("MODRINTH_TOKEN"), "{no_token}");
    assert!(
        channel_to_a_server.contains("`--channel`"),
        "{channel_to_a_server}"
    );
    assert!(!project.path().join("out").exists());
    assert!(!project.path().join("smp").exists());
}
