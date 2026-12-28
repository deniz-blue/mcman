mod common;

use tempfile::TempDir;

#[test]
fn an_ftp_password_in_the_environment_stands_in_for_a_terminal() {
    let project = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        "use file \"./options.txt\"\ntarget smp path=\"./smp\"\n",
    );
    write("options.txt", "fov:90");
    let publish = |password: Option<&str>| {
        let output = common::mcman(project.path(), |command| {
            command.args(["publish", "smp", "ftp://me@127.0.0.1:1/mc", "--yes"]);
            if let Some(password) = password {
                command.env("FTP_PASSWORD", password);
            }
        });
        assert!(!output.status.success());

        String::from_utf8_lossy(&output.stderr).into_owned()
    };

    let without = publish(None);
    let with = publish(Some("hunter2"));

    assert!(without.contains("FTP_PASSWORD"), "{without}");
    assert!(with.contains("could not connect"), "{with}");
    assert!(!with.contains("hunter2"), "{with}");
}
