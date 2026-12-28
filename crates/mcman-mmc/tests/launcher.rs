use std::path::{Path, PathBuf};

use mcman_mmc::{
    Instance, Launcher, LauncherKind, LauncherPlaces, LoaderVersion, MmcError, NewInstance,
};
use mcman_types::ModLoader;
use tempfile::TempDir;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a directory");
    std::fs::write(path, text).expect("writes");
}

fn launcher(data: &Path) -> Launcher {
    Launcher::with_data_folder("prismlauncher", data)
}

fn neoforge(name: &str) -> NewInstance {
    NewInstance {
        name: name.to_owned(),
        minecraft: "1.21.1".to_owned(),
        loader: Some(LoaderVersion {
            loader: ModLoader::NeoForge,
            version: "21.1.251".to_owned(),
        }),
        patches: Vec::new(),
    }
}

fn names(instances: &[Instance]) -> Vec<&str> {
    instances
        .iter()
        .map(|instance| instance.name.as_str())
        .collect()
}

#[tokio::test]
async fn a_new_instance_is_read_back() {
    let data = TempDir::new().expect("a temp dir");

    let made = launcher(data.path())
        .create_instance(&neoforge("Neko \"client\"; #2"))
        .await
        .expect("creates");

    assert_eq!(made.name, "Neko \"client\"; #2");
    assert_eq!(made.id(), "Neko -client-; #2");
    assert_eq!(made.minecraft.as_deref(), Some("1.21.1"));
    assert_eq!(made.loader, neoforge("").loader);
    assert_eq!(made.folder.parent(), Some(&*data.path().join("instances")));
    assert_eq!(made.game_folder(), made.folder.join("minecraft"));
    assert_eq!(
        launcher(data.path()).instances().expect("lists"),
        vec![made]
    );
}

#[tokio::test]
async fn an_instance_never_takes_the_folder_of_another() {
    let data = TempDir::new().expect("a temp dir");
    write(&data.path().join("instances/pack/notes.txt"), "mine");

    let launcher = launcher(data.path());
    let first = launcher
        .create_instance(&neoforge("pack"))
        .await
        .expect("creates");
    let second = launcher
        .create_instance(&neoforge("pack"))
        .await
        .expect("creates");
    let odd = launcher
        .create_instance(&neoforge("../up!"))
        .await
        .expect("creates");

    assert_eq!(first.id(), "pack(1)");
    assert_eq!(second.id(), "pack(2)");
    assert_eq!(odd.folder.parent(), Some(&*data.path().join("instances")));
    assert!(!odd.id().contains('!'), "{}", odd.id());
    assert!(!data.path().join("instances/pack/instance.cfg").exists());
    let again = neoforge("other").write_to(&first.folder).await;
    assert!(matches!(again, Err(MmcError::InstanceExists { .. })));
    assert_eq!(Instance::read(&first.folder).expect("reads").name, "pack");
}

#[test]
fn instances_come_from_every_folder_the_launcher_is_set_to() {
    let data = TempDir::new().expect("a temp dir");
    let elsewhere = TempDir::new().expect("a temp dir");
    let more = TempDir::new().expect("a temp dir");
    write(
        &data.path().join("prismlauncher.cfg"),
        &format!(
            "[General]\nInstanceDir={}\nAdditionalInstanceDirs=\"[\\\"{}\\\"]\"\n",
            elsewhere.path().display(),
            more.path().display()
        ),
    );
    write(
        &elsewhere.path().join("b/instance.cfg"),
        "InstanceType=OneSix\nname=Beta\n",
    );
    write(
        &elsewhere.path().join("b/mmc-pack.json"),
        r#"{"formatVersion":1,"components":[
            {"uid":"net.minecraft","cachedVersion":"1.20.1"},
            {"uid":"net.fabricmc.fabric-loader","version":"0.16.10"}]}"#,
    );
    write(&elsewhere.path().join("not-an-instance/file"), "");
    write(
        &more.path().join("a/instance.cfg"),
        "[General]\nConfigVersion=1.3\nname=alpha\n",
    );
    write(&more.path().join("a/mmc-pack.json"), "not json");
    write(
        &data.path().join("instances/unused/instance.cfg"),
        "name=x\n",
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(elsewhere.path().join("b"), more.path().join("linked"))
        .expect("links");

    let instances = launcher(data.path()).instances().expect("lists");

    assert_eq!(names(&instances), ["alpha", "Beta"]);
    assert_eq!(instances[0].minecraft, None);
    assert_eq!(instances[1].minecraft.as_deref(), Some("1.20.1"));
    assert_eq!(
        instances[1].loader,
        Some(LoaderVersion {
            loader: ModLoader::Fabric,
            version: "0.16.10".to_owned()
        })
    );
}

#[test]
fn native_and_flatpak_installs_are_both_found() {
    let home = TempDir::new().expect("a temp dir");
    let places = LauncherPlaces {
        home: Some(home.path().to_owned()),
        user_data: Some(home.path().join(".local/share")),
        ..LauncherPlaces::default()
    };
    assert!(Launcher::installed_in(&places).is_empty());

    let native = home.path().join(".local/share/PrismLauncher");
    let flatpak = home
        .path()
        .join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher");
    std::fs::create_dir_all(&native).expect("a directory");
    std::fs::create_dir_all(&flatpak).expect("a directory");
    let found: Vec<(LauncherKind, PathBuf)> = Launcher::installed_in(&places)
        .into_iter()
        .map(|launcher| (launcher.kind, launcher.data_folder))
        .collect();
    assert_eq!(
        found,
        [
            (LauncherKind::Prism, native),
            (LauncherKind::PrismFlatpak, flatpak.clone())
        ]
    );

    let moved = LauncherPlaces {
        data_folder_override: Some(home.path().join("moved")),
        prism_program: Some("prismlauncher".into()),
        ..places
    };
    assert_eq!(
        Launcher::installed_in(&moved)[0].data_folder,
        home.path().join("moved")
    );
}

#[cfg(unix)]
#[tokio::test]
async fn launching_names_the_instance_to_the_program() {
    use std::{os::unix::fs::PermissionsExt, time::Duration};

    let data = TempDir::new().expect("a temp dir");
    let asked = data.path().join("asked");
    let program = data.path().join("fake-launcher");
    write(
        &program,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {0}.part\nmv {0}.part {0}\n",
            asked.display()
        ),
    );
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("runs");
    let launcher = Launcher::with_data_folder(program.as_os_str(), data.path());
    let instance = launcher
        .create_instance(&neoforge("my pack"))
        .await
        .expect("creates");

    launcher.launch(&instance).expect("starts");

    for _ in 0..100 {
        if asked.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        std::fs::read_to_string(&asked).expect("was run"),
        format!("--dir\n{}\n--launch\nmy pack\n", data.path().display())
    );

    let without = Launcher::installed_in(&LauncherPlaces {
        user_data: Some(data.path().to_owned()),
        data_folder_override: Some(data.path().to_owned()),
        ..LauncherPlaces::default()
    });
    assert!(matches!(
        without[0].launch(&instance),
        Err(MmcError::NoProgram)
    ));
}
