use std::sync::Arc;

use mcman::{
    context::AppContext,
    core::{checksum::ChecksumAlgorithm, kdl::KdlRead, location::Location},
    flat,
    lockfile::LockedTarget,
    manifest::{Include, Manifest, MrpackInclude},
    output::TaskHandle,
    package::{source::PackageFile, Package},
    resolve::{self, LockfileReuse, ResolveError},
    store::Store,
};
use tempfile::TempDir;

mod common;

const PACK_ENTRIES: [(&str, &[u8]); 3] = [
    ("overrides/config/shared.toml", b"shared"),
    ("overrides/config/both.toml", b"generic"),
    ("server-overrides/config/both.toml", b"for servers"),
];

async fn resolve(checksum: Option<&str>) -> (TempDir, Result<LockedTarget, ResolveError>) {
    let root = TempDir::new().expect("a temp dir");
    let bytes = common::mrpack(&PACK_ENTRIES);
    std::fs::write(root.path().join("Pack-1.2.mrpack"), &bytes).expect("writes the pack");

    let declared = match checksum {
        Some(digest) => format!(" sha512=\"{digest}\""),
        None => String::new(),
    };
    let text = format!(
        "platform minecraft version=\"1.21.1\"\n\
         include mrpack \"Pack-1.2.mrpack\"{declared}\n\
         target \"smp\" path=\"./run/smp\" type=\"server\"\n"
    );

    let path = root.path().join("mcman.kdl");
    std::fs::write(&path, &text).expect("writes the manifest");

    let manifest =
        Manifest::parse_from_str(&path.to_string_lossy(), &text).expect("the manifest parses");
    let flat = flat::from_manifest(&manifest).expect("the manifest flattens");

    let store = Store::open(root.path().join("store"))
        .await
        .expect("the store opens");
    let ctx = AppContext::new(Arc::new(store));

    let locked = resolve::resolve_target(
        &ctx,
        &Location::Path(path),
        &flat.targets[0],
        None,
        &LockfileReuse::Prefer,
        &TaskHandle::silent(),
    )
    .await;

    (root, locked)
}

#[tokio::test]
async fn a_pack_include_locks_the_files_its_side_keeps() {
    let (_root, locked) = resolve(None).await;
    let locked = locked.expect("the pack resolves");
    let include = &locked.includes[0];

    let files: Vec<_> = include
        .packages
        .iter()
        .flat_map(|package| match package {
            Package::Files(files) => files.as_slice(),
            Package::Built(_) => &[],
        })
        .collect();

    let downloads: Vec<_> = files
        .iter()
        .filter_map(|file| match file {
            PackageFile::Download(download) => Some(download.path.to_string()),
            _ => None,
        })
        .collect();

    assert_eq!(downloads, ["mods/lithium.jar", "mods/spark.jar"]);

    let stored: Vec<_> = files
        .iter()
        .filter_map(|file| match file {
            PackageFile::Object(file) => Some(file),
            _ => None,
        })
        .collect();

    let overrides: Vec<_> = stored.iter().map(|file| file.path.to_string()).collect();
    assert_eq!(overrides, ["config/both.toml", "config/shared.toml"]);
    assert_eq!(stored[0].object.key, blake3::hash(b"for servers").into());
}

#[tokio::test]
async fn a_resolved_pack_pins_the_archive_it_read() {
    let (_root, locked) = resolve(None).await;
    let locked = locked.expect("the pack resolves");

    let Include::Mrpack(resolved) = &locked.includes[0].resolved else {
        unreachable!("an mrpack include resolves to an mrpack include");
    };

    let expected = ChecksumAlgorithm::Sha512.digest(&common::mrpack(&PACK_ENTRIES));
    assert_eq!(
        resolved
            .checksums
            .as_ref()
            .and_then(|checksums| checksums.get(ChecksumAlgorithm::Sha512)),
        Some(expected.as_str())
    );

    assert_eq!(
        locked.includes[0].requested,
        Include::Mrpack(MrpackInclude {
            location: Location::Path("Pack-1.2.mrpack".into()),
            checksums: None,
        })
    );
}

#[tokio::test]
async fn a_pack_that_does_not_match_its_checksum_is_rejected() {
    let (_root, locked) = resolve(Some(&"0".repeat(128))).await;
    let error = locked.expect_err("the checksum does not match");

    let ResolveError::Provider { source, .. } = &error else {
        panic!("expected a provider error, got: {error}");
    };

    assert!(
        error.to_string().contains("Pack-1.2.mrpack"),
        "expected the pack in the error, got: {error}"
    );
    assert!(
        source.to_string().contains("expected"),
        "expected a mismatch, got: {source}"
    );
}
