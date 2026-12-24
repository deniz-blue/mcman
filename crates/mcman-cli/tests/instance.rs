mod common;

use std::{path::Path, process::Output};

use common::mcman;
use tempfile::TempDir;

fn init_instance(folder: &Path, arguments: &[&str]) -> Output {
    mcman(folder, |command| {
        command
            .args(["init", "mmc", "pack", "--minecraft", "1.21.1"])
            .args(arguments);
    })
}

#[test]
fn an_instance_that_updates_itself_is_made_once() {
    let folder = TempDir::new().expect("a temp dir");
    let read = |file: &str| std::fs::read_to_string(folder.path().join(file)).expect("is written");

    let output = init_instance(
        folder.path(),
        &[
            "--fabric",
            "0.16.10",
            "--unsup",
            "https://example.com/pack.toml",
            "--unsup-version",
            "1.2.7",
        ],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(read("pack/instance.cfg").contains("name=pack\n"));
    let components = read("pack/mmc-pack.json");
    for uid in [
        "net.minecraft",
        "net.fabricmc.fabric-loader",
        "com.unascribed.unsup",
    ] {
        assert!(components.contains(uid), "{components}");
    }
    assert!(read("pack/patches/com.unascribed.unsup.json").contains("com.unascribed:unsup:1.2.7"));
    assert!(read("pack/.minecraft/unsup.ini").contains("source=https://example.com/pack.toml"));

    let again = init_instance(folder.path(), &["--neoforge", "21.1.1"]);

    assert!(!again.status.success());
    let error = String::from_utf8_lossy(&again.stderr);
    assert!(error.contains("mcman::instance_exists"), "{error}");
    assert!(!read("pack/mmc-pack.json").contains("net.neoforged"));
}
