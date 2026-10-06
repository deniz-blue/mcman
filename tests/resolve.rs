use std::sync::Arc;

use mcman::{
    context::AppContext,
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        kdl::KdlRead,
        location::Location,
    },
    flat::{self, FlatManifest},
    lockfile::LockedTarget,
    manifest::Manifest,
    output::TaskHandle,
    package::Package,
    package_cache::cache_packages,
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

struct PackProject {
    _root: TempDir,
    ctx: AppContext,
    manifest: Location,
    flat: FlatManifest,
}

impl PackProject {
    async fn new(checksum: Option<&str>) -> Self {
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

        Self {
            _root: root,
            ctx: AppContext::new(Arc::new(store)),
            manifest: Location::Path(path),
            flat,
        }
    }

    async fn resolve(&self) -> Result<LockedTarget, ResolveError> {
        resolve::resolve_target(
            &self.ctx,
            &self.manifest,
            &self.flat.targets[0],
            None,
            &LockfileReuse::Prefer,
            &TaskHandle::silent(),
        )
        .await
    }
}

#[tokio::test]
async fn a_pack_include_locks_the_files_its_side_keeps() {
    let project = PackProject::new(None).await;
    let locked = project.resolve().await.expect("the pack resolves");
    let packages = &locked.includes[0].packages;

    let downloads: Vec<_> = packages
        .iter()
        .flat_map(|package| match package {
            Package::Downloads(downloads) => downloads.as_slice(),
            _ => &[],
        })
        .map(|download| download.path.to_string())
        .collect();
    assert_eq!(downloads, ["mods/lithium.jar", "mods/spark.jar"]);

    let [.., Package::Extracted(extracted)] = packages.as_slice() else {
        panic!("the overrides are one extract package: {packages:?}");
    };
    let entries: Vec<_> = extracted
        .iter()
        .map(|file| (file.entry.to_string(), file.path.to_string()))
        .collect();
    assert_eq!(
        entries,
        [
            (
                "server-overrides/config/both.toml".into(),
                "config/both.toml".into()
            ),
            (
                "overrides/config/shared.toml".into(),
                "config/shared.toml".into()
            ),
        ] as [(String, String); 2]
    );
    assert_eq!(
        extracted[0].checksums,
        Checksums::of_bytes(ChecksumAlgorithm::Sha512, b"for servers")
    );

    let resolved_into_store = project
        .ctx
        .store
        .object_exists(&blake3::hash(b"for servers").into())
        .await
        .expect("the store answers");
    assert!(!resolved_into_store, "resolve leaves the store alone");
}

#[tokio::test]
async fn an_extracted_package_is_read_back_from_the_pack() {
    let project = PackProject::new(None).await;
    let locked = project.resolve().await.expect("the pack resolves");
    let entries: Vec<_> = locked.package_entries().collect();
    let extracted = entries
        .iter()
        .find(|entry| matches!(entry.package, Package::Extracted(_)))
        .expect("the include has an extract package");

    let cached = cache_packages(
        &project.ctx,
        &project.manifest,
        std::slice::from_ref(extracted),
        &TaskHandle::silent(),
    )
    .await
    .expect("the overrides are extracted");
    let files = cached.files_of(extracted).expect("the package is cached");

    assert_eq!(files[0].path.to_string(), "config/both.toml");
    assert_eq!(
        project
            .ctx
            .store
            .read_object(&files[0].object.key)
            .await
            .expect("the object reads"),
        b"for servers"
    );
}

#[tokio::test]
async fn a_pack_that_does_not_match_its_checksum_is_rejected() {
    let project = PackProject::new(Some(&"0".repeat(128))).await;
    let error = project
        .resolve()
        .await
        .expect_err("the checksum does not match");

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
