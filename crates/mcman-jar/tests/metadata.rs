use std::io::{Cursor, Write};

use mcman_jar::{DeclaredMod, DependencyKind, JarError, JarMetadata, Loader, VersionRange};
use mcman_types::Side;
use zip::{write::FileOptions, ZipWriter};

fn jar(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
    let mut jar = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, text) in files {
        jar.start_file(*path, FileOptions::default()).unwrap();
        jar.write_all(text.as_bytes()).unwrap();
    }
    jar.finish().unwrap()
}

fn read(files: &[(&str, &str)]) -> JarMetadata {
    let read = JarMetadata::read(jar(files)).unwrap();
    assert!(read.unreadable.is_empty(), "{:?}", read.unreadable);
    read
}

fn needed(read: &JarMetadata) -> Vec<(String, DependencyKind)> {
    let dependencies = read.mods().flat_map(|declared| &declared.dependencies);
    dependencies
        .map(|needed| {
            let ids: Vec<&str> = needed.any_of.iter().map(|one| one.id.as_str()).collect();
            (ids.join("|"), needed.kind)
        })
        .collect()
}

fn first(read: &JarMetadata) -> &DeclaredMod {
    read.mods().next().expect("a mod")
}

fn written(range: &str) -> VersionRange {
    VersionRange::Written(range.to_owned())
}

fn as_needed(expected: &[(&str, DependencyKind)]) -> Vec<(String, DependencyKind)> {
    let owned = expected.iter();
    owned.map(|(id, kind)| (id.to_string(), *kind)).collect()
}

#[test]
fn a_jar_for_several_loaders_gives_all_of_them() {
    let read = read(&[
        (
            "fabric.mod.json",
            "{\"id\":\"lamps\",\"version\":\"1.0\",\"description\":\"two\nlines \\\" here\"}",
        ),
        (
            "META-INF/neoforge.mods.toml",
            "[[mods]]\nmodId=\"lamps_neo\"\n[[mods]]\nmodId=\"lamps_extra\"\n",
        ),
        ("plugin.yml", "name: Lamps\nversion: 1.10\n"),
        ("velocity-plugin.json", r#"{"id":"lampsproxy"}"#),
        (
            "META-INF/sponge_plugins.json",
            r#"{"global":{"version":"3"},"plugins":[{"id":"spongelamps"}]}"#,
        ),
    ]);

    let found: Vec<_> = read
        .mods()
        .map(|declared| {
            (
                declared.loader,
                declared.id.as_str(),
                declared.version.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (Loader::NeoForge, "lamps_neo", None),
            (Loader::NeoForge, "lamps_extra", None),
            (Loader::Fabric, "lamps", Some("1.0")),
            (Loader::Bukkit, "Lamps", Some("1.10")),
            (Loader::Velocity, "lampsproxy", None),
            (Loader::Sponge, "spongelamps", Some("3")),
        ]
    );
}

#[test]
fn mods_toml_dependencies_have_a_kind_a_range_and_a_side() {
    let toml = r#"
credits = ["any", "type"]
[[mods]]
modId = "lamps"
version = "${file.jarVersion}"
displayName = "Lamps"
[[dependencies.lamps]]
modId = "create"
type = "required"
versionRange = "[6,)"
side = "CLIENT"
[[dependencies.lamps]]
modId = "jei"
mandatory = false
[[dependencies.lamps]]
modId = "oldlamps"
type = "incompatible"
"#;
    let manifest = "Manifest-Version: 1.0\r\nImplementation-Version: 2.5\r\n";
    let read = read(&[
        ("META-INF/MANIFEST.MF", manifest),
        ("META-INF/mods.toml", toml),
    ]);

    let lamps = first(&read);
    assert_eq!(lamps.loader, Loader::Forge);
    assert_eq!(lamps.version.as_deref(), Some("2.5"));
    assert_eq!(lamps.name.as_deref(), Some("Lamps"));
    assert_eq!(lamps.dependencies[0].side, Side::Client);
    assert_eq!(lamps.dependencies[0].any_of[0].versions, written("[6,)"));
    assert_eq!(
        needed(&read),
        as_needed(&[
            ("create", DependencyKind::Required),
            ("jei", DependencyKind::Optional),
            ("oldlamps", DependencyKind::Incompatible),
        ])
    );
}

#[test]
fn forges_file_is_neoforges_when_it_needs_neoforge() {
    let toml = "[[mods]]\nmodId=\"lamps\"\n[[dependencies.lamps]]\nmodId=\"neoforge\"\n";
    let read = read(&[("META-INF/mods.toml", toml)]);

    assert_eq!(first(&read).loader, Loader::NeoForge);
}

#[test]
fn fabric_and_quilt_dependencies_are_read() {
    let fabric = r#"{"id":"lamps","provides":["lights"],"depends":{"minecraft":["1.21","1.21.1"]},"suggests":{"modmenu":"*"},"breaks":{"oldlamps":"*"}}"#;
    let quilt = r#"{"quilt_loader":{"id":"lamps","version":"1","metadata":{"name":"Lamps"},"provides":[{"id":"lights","version":"1"}],"depends":["minecraft",{"id":"qsl","versions":">=2"},[{"id":"a"},{"id":"b"}]]}}"#;
    let read = read(&[("fabric.mod.json", fabric), ("quilt.mod.json", quilt)]);

    let mods: Vec<&DeclaredMod> = read.mods().collect();
    assert_eq!(mods[0].provides[0].id, "lights");
    assert_eq!(mods[1].provides[0].id, "lights");
    assert_eq!(mods[1].provides[0].version.as_deref(), Some("1"));
    assert_eq!(mods[1].name.as_deref(), Some("Lamps"));
    let minecraft = &mods[0].dependencies[0];
    assert_eq!(
        minecraft.any_of[0].versions,
        VersionRange::AnyOf(vec![written("1.21"), written("1.21.1")])
    );
    assert_eq!(
        needed(&read),
        as_needed(&[
            ("minecraft", DependencyKind::Required),
            ("modmenu", DependencyKind::Suggested),
            ("oldlamps", DependencyKind::Incompatible),
            ("minecraft", DependencyKind::Required),
            ("qsl", DependencyKind::Required),
            ("a|b", DependencyKind::Required),
        ])
    );
}

#[test]
fn fabric_and_quilt_environments_give_a_side() {
    let fabric = |environment: &str| format!(r#"{{"id":"lamps","environment":"{environment}"}}"#);
    let quilt = |environment: &str| {
        format!(
            r#"{{"quilt_loader":{{"id":"lamps"}},"minecraft":{{"environment":"{environment}"}}}}"#
        )
    };

    for (file, text, side) in [
        ("fabric.mod.json", fabric("client"), Side::Client),
        ("fabric.mod.json", fabric("server"), Side::Server),
        ("fabric.mod.json", fabric("*"), Side::Both),
        ("quilt.mod.json", quilt("client"), Side::Client),
        ("quilt.mod.json", quilt("dedicated_server"), Side::Server),
        ("quilt.mod.json", quilt("*"), Side::Both),
    ] {
        let read = read(&[(file, &text)]);

        assert_eq!(first(&read).runs_on, side, "{text}");
    }
}

#[test]
fn plugin_dependencies_are_read() {
    let bukkit = "name: Lamps\ndepend: [Vault]\nsoftdepend: WorldEdit\n";
    let paper = "name: Lamps\ndependencies:\n  bootstrap:\n    Registry:\n  server:\n    Vault:\n      required: false\n";
    let velocity =
        r#"{"id":"lamps","dependencies":[{"id":"luckperms","optional":true},{"id":"core"}]}"#;
    let read = read(&[
        ("paper-plugin.yml", paper),
        ("plugin.yml", bukkit),
        ("bungee.yml", "name: Lamps\ndepends: [Core]\n"),
        ("velocity-plugin.json", velocity),
    ]);

    assert_eq!(
        needed(&read),
        as_needed(&[
            ("Registry", DependencyKind::Required),
            ("Vault", DependencyKind::Optional),
            ("Vault", DependencyKind::Required),
            ("WorldEdit", DependencyKind::Optional),
            ("Core", DependencyKind::Required),
            ("luckperms", DependencyKind::Optional),
            ("core", DependencyKind::Required),
        ])
    );
}

#[test]
fn one_broken_file_does_not_hide_the_others() {
    let read = JarMetadata::read(jar(&[
        ("fabric.mod.json", "{"),
        ("plugin.yml", "name: Lamps\n"),
    ]))
    .unwrap();

    assert_eq!(read.unreadable[0].path, "fabric.mod.json");
    assert_eq!(read.mods().count(), 1);
}

#[test]
fn a_jar_without_metadata_is_empty_and_other_files_are_an_error() {
    assert!(read(&[("a/A.class", "")]).mods().next().is_none());
    let error = JarMetadata::read(Cursor::new(b"hello".to_vec())).unwrap_err();
    assert!(matches!(error, JarError::Archive(_)));
}

#[test]
#[ignore = "reads the jars in the folder MCMAN_JARS"]
fn real_jars_can_be_read() {
    let folder = std::env::var("MCMAN_JARS").expect("MCMAN_JARS");
    let mut unread = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let read = JarMetadata::read(std::fs::File::open(&path).unwrap()).unwrap();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        for declared in read.mods() {
            println!(
                "MOD\t{file}\t{}\t{}\t{:?}\t{}",
                declared.loader,
                declared.id,
                declared.version,
                declared.dependencies.len()
            );
        }
        if read.mods().next().is_none() {
            println!("NONE\t{file}");
        }
        if !read.unreadable.is_empty() {
            unread.push((file, read.unreadable));
        }
    }
    assert!(unread.is_empty(), "{unread:#?}");
}

#[test]
fn mods_toml_keeps_its_mods_when_a_dependency_table_is_misshapen() {
    let mods = "[[mods]]\nmodId=\"lamps\"\n";
    let nested = format!(
        "{mods}[[dependencies.1.21.5-1.12]]\nmodId=\"wires\"\n[[dependencies.lamps]]\nmodId=\"glass\"\nmandatory=true\n"
    );
    let unnamed = format!("{mods}[[dependencies]]\nmodId=\"wires\"\n");

    for (toml, expected) in [
        (nested, vec![("glass", DependencyKind::Required)]),
        (unnamed, Vec::new()),
    ] {
        let read = read(&[("META-INF/neoforge.mods.toml", &toml)]);
        assert_eq!(first(&read).id, "lamps");
        assert_eq!(needed(&read), as_needed(&expected));
    }
}

#[test]
fn the_jar_version_is_the_whole_value_of_the_main_section() {
    let long = "1234567890".repeat(8);
    let wrapped = format!(
        "Manifest-Version: 1.0\r\nImplementation-Version: {}\r\n {}\r\n\r\nName: a/\r\nImplementation-Version: 9\r\n",
        &long[..44],
        &long[44..]
    );
    let of_a_package = "Manifest-Version: 1.0\r\n\r\nName: a/\r\nImplementation-Version: 9\r\n";
    let toml = "[[mods]]\nmodId=\"lamps\"\nversion=\"${file.jarVersion}\"\n";

    for (manifest, version) in [
        (wrapped.as_str(), Some(long.as_str())),
        (of_a_package, None),
    ] {
        let read = read(&[
            ("META-INF/MANIFEST.MF", manifest),
            ("META-INF/mods.toml", toml),
        ]);
        assert_eq!(first(&read).version.as_deref(), version);
    }
}
