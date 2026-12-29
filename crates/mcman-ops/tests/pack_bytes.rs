mod common;

use std::{
    fmt::Write,
    fs,
    io::{Cursor, Read},
};

use common::ScratchProject;
use expect_test::expect_file;
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    location::Location,
    relative_path::RelativePath,
};
use mcman_kdl::KdlRead;
use mcman_model::{
    addons::OptionalInstall,
    lockfile::{LockedTarget, Lockfile},
    manifest::{EntryKind, TargetType},
    package::source::{curseforge::CurseForgeOrigin, download::Download, modrinth::ModrinthOrigin},
};
use mcman_modpack::{
    curseforge::CurseForgeReader, mrpack::MrpackReader, packweave::PackweavePackReader,
    packwiz::PackwizPackReader,
};
use mcman_ops::{
    context::AppContext,
    export::{curseforge, mrpack, packweave, packwiz, unsup},
    package_cache::ObjectFile,
    target_file::{FileContents, TargetFile},
};
use mcman_output::TaskHandle;
use mcman_types::Side;
use tempfile::TempDir;
use zip::ZipArchive;

use ChecksumAlgorithm::{Sha1, Sha256, Sha512};

const LOCKED: &str = r#"lock version=1
target pack type=mrpack {
    meta name="My Pack" version="1.0.0" author=miso description="A made-up pack" unsup="1.1.0"
    platform minecraft version="1.21.1"
    platform fabric loader="0.16.10"
}
"#;
const FLAVORS: &str = "[metafile.sodium]\nflavor = \"extra\"\n";

struct Packing {
    project: ScratchProject,
    ctx: AppContext,
}

impl Packing {
    async fn new() -> Self {
        let project = ScratchProject::new("");
        let ctx = project.context().await;

        Self { project, ctx }
    }

    async fn stored(&self, at: &str, contents: &str, executable: bool) -> ObjectFile {
        let object = self
            .ctx
            .store
            .objects()
            .put_bytes(contents.as_bytes())
            .await;

        ObjectFile {
            path: path(at),
            object: object.expect("stored"),
            executable,
        }
    }

    async fn loose(&self, at: &str, side: Side, contents: &str) -> TargetFile {
        let file = self.stored(at, contents, at.ends_with(".sh")).await;
        let contents = FileContents::Cached {
            file,
            download: None,
        };

        target_file(at, side, contents)
    }

    async fn downloaded(&self, at: &str, side: Side, download: Download) -> TargetFile {
        let cached = self.stored(at, &format!("bytes of {at}\n"), false).await;
        let contents = FileContents::Download {
            download,
            cached: Some(cached),
        };

        target_file(at, side, contents)
    }

    async fn files(&self) -> Vec<TargetFile> {
        let mut sodium = download_of("mods/sodium.jar", &[Sha1, Sha512]);
        sodium.modrinth = Some(ModrinthOrigin {
            project_id: "AANobbMI".into(),
            project_slug: Some("sodium".into()),
            project_title: "Sodium".into(),
            version_id: "SodOld13".into(),
        });
        let mut jei = download_of("mods/jei.jar", &[Sha1]);
        jei.curseforge = Some(CurseForgeOrigin {
            project_id: 238_222,
            project_title: Some("JEI".into()),
            file_id: 111,
        });
        let mut other = download_of("mods/other.jar", &[Sha256]);
        other.size = None;
        let extra = download_of("mods/extra.jar", &[Sha1, Sha512]);
        let mut textures = download_of("resourcepacks/faithful.zip", &[Sha1, Sha512]);
        textures.modrinth = Some(ModrinthOrigin {
            project_id: "FaithFul".into(),
            project_slug: None,
            project_title: "Faithful".into(),
            version_id: "FaithV01".into(),
        });

        let mut other = self.downloaded("mods/other.jar", Side::Server, other).await;
        other.display_name = Some("Other Mod".into());
        let mut extra = self.downloaded("mods/extra.jar", Side::Both, extra).await;
        extra.optional = Some(OptionalInstall {
            on_by_default: false,
            description: Some("More of it".into()),
        });

        vec![
            self.downloaded("mods/sodium.jar", Side::Both, sodium).await,
            self.downloaded("mods/jei.jar", Side::Client, jei).await,
            other,
            extra,
            self.downloaded("resourcepacks/faithful.zip", Side::Client, textures)
                .await,
            self.loose("config/a.toml", Side::Both, "a = 1\n").await,
            self.loose("start.sh", Side::Both, "#!/bin/sh\n").await,
            self.loose("server.properties", Side::Server, "motd=hi\n")
                .await,
            self.loose("options.txt", Side::Client, "fov:1.0\n").await,
        ]
    }

    fn bytes_of(&self, file: &ObjectFile) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut object = self
            .ctx
            .store
            .objects()
            .open(&file.object.key)
            .expect("the object");
        object.read_to_end(&mut bytes).expect("its bytes");

        bytes
    }

    fn listing(&self, files: &[ObjectFile]) -> String {
        let mut files: Vec<&ObjectFile> = files.iter().collect();
        files.sort_by_key(|file| file.path.to_string());
        let mut listing = String::new();

        for file in files {
            let mode = if file.executable { " executable" } else { "" };
            writeln!(listing, "== {}{mode}", file.path).expect("written");
            let bytes = self.bytes_of(file);
            if bytes.starts_with(b"PK") {
                list_zip(&mut listing, &bytes);
            } else {
                list_text(&mut listing, &String::from_utf8(bytes).expect("text"));
            }
        }

        listing
    }

    fn unpacked(&self, files: &[ObjectFile]) -> TempDir {
        let folder = TempDir::new().expect("a temp dir");

        for file in files {
            let written = folder.path().join(file.path.to_string());
            fs::create_dir_all(written.parent().expect("a parent")).expect("a directory");
            fs::write(written, self.bytes_of(file)).expect("written");
        }

        folder
    }
}

fn path(text: &str) -> RelativePath {
    RelativePath::parse(text).expect("a path")
}

fn target(kind: TargetType) -> LockedTarget {
    let mut lockfile = Lockfile::parse_from_str("mcman.lock", LOCKED).expect("a lockfile");

    LockedTarget {
        kind,
        ..lockfile.targets.remove(0)
    }
}

fn target_file(at: &str, side: Side, contents: FileContents) -> TargetFile {
    TargetFile {
        path: path(at),
        side,
        overwrite: None,
        display_name: None,
        metafile: None,
        optional: None,
        kind: EntryKind::Use,
        declared_by: format!("use {at}"),
        declaring_directory: RelativePath::default(),
        contents,
    }
}

fn download_of(at: &str, algorithms: &[ChecksumAlgorithm]) -> Download {
    let bytes = format!("bytes of {at}\n");
    let checksums = algorithms
        .iter()
        .map(|algorithm| {
            let digest = algorithm.digest(bytes.as_bytes());

            Checksums::new(*algorithm, digest).expect("a checksum")
        })
        .reduce(Checksums::merge)
        .expect("an algorithm");
    let (_, name) = at.split_once('/').expect("a folder");

    Download {
        url: format!("https://cdn.invalid/{at}"),
        path: path(name),
        checksums,
        size: Some(bytes.len() as u64),
        modrinth: None,
        curseforge: None,
    }
}

fn list_text(listing: &mut String, text: &str) {
    listing.push_str(text);
    if !text.ends_with('\n') {
        listing.push_str("\n(no newline at the end)\n");
    }
}

fn list_zip(listing: &mut String, bytes: &[u8]) {
    writeln!(listing, "zip sha256 {}", Sha256.digest(bytes)).expect("written");
    let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("a zip");

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("an entry");
        let mode = entry.unix_mode().unwrap_or_default();
        writeln!(
            listing,
            "-- {} {mode:o} {:?}",
            entry.name(),
            entry.compression()
        )
        .expect("written");
        let mut text = String::new();
        entry.read_to_string(&mut text).expect("text");
        list_text(listing, &text);
    }
}

#[tokio::test]
async fn an_mrpack() {
    let packing = Packing::new().await;
    let files = packing.files().await;

    let pack = mrpack::export(&packing.ctx, &target(TargetType::Mrpack), &files)
        .await
        .expect("exported");

    expect_file!["fixtures/pack_bytes/mrpack.txt"]
        .assert_eq(&packing.listing(std::slice::from_ref(&pack)));

    let archive = ZipArchive::new(Cursor::new(packing.bytes_of(&pack))).expect("a zip");
    let mut reader = MrpackReader::open(archive).expect("an mrpack");
    let mut read = format!("{:#?}\n", reader.index);
    for side in [Side::Both, Side::Client, Side::Server] {
        for file in reader.files(side) {
            writeln!(read, "{side} lists {}", file.path).expect("written");
        }
        for entry in reader.override_entries(side).expect("overrides") {
            writeln!(
                read,
                "{side} copies {} to {} for {}, executable {}",
                entry.name, entry.path, entry.side, entry.executable
            )
            .expect("written");
        }
    }
    expect_file!["fixtures/pack_bytes/mrpack_read.txt"].assert_eq(&read);
}

#[tokio::test]
async fn a_curseforge_pack() {
    let packing = Packing::new().await;
    let files = packing.files().await;

    let pack = curseforge::export(&packing.ctx, &target(TargetType::CurseForge), &files)
        .await
        .expect("exported");

    let mut listing = packing.listing(std::slice::from_ref(&pack.archive));
    for file in &pack.not_on_curseforge {
        writeln!(listing, "not on CurseForge: {file}").expect("written");
    }
    expect_file!["fixtures/pack_bytes/curseforge.txt"].assert_eq(&listing);

    let archive = ZipArchive::new(Cursor::new(packing.bytes_of(&pack.archive))).expect("a zip");
    let mut reader = CurseForgeReader::open(archive).expect("a CurseForge pack");
    let overrides = reader.override_entries().expect("overrides");
    let read = format!(
        "{:#?}\n{:#?}\n{overrides:#?}\n",
        reader.manifest,
        reader.loader_versions()
    );
    expect_file!["fixtures/pack_bytes/curseforge_read.txt"].assert_eq(&read);
}

#[tokio::test]
async fn a_packwiz_pack() {
    let packing = Packing::new().await;
    let mut files = packing.files().await;
    files.retain(|file| file.side == Side::Both || file.contents.download().is_some());
    let kept = download_of("mods/kept.jar", &[Sha1]);
    let mut kept = packing.downloaded("mods/kept.jar", Side::Both, kept).await;
    kept.overwrite = Some(false);
    let mut kept_config = packing
        .loose("config/kept.toml", Side::Both, "b = 2\n")
        .await;
    kept_config.overwrite = Some(false);
    let flavors = packing.loose("unsup.toml", Side::Both, FLAVORS).await;
    files.extend([kept, kept_config, flavors]);
    let locked = target(TargetType::Packwiz { side: Side::Both });

    let pack = packwiz::export(&packing.ctx, &locked, &files, &TaskHandle::silent(), "")
        .await
        .expect("exported");

    expect_file!["fixtures/pack_bytes/packwiz.txt"].assert_eq(&packing.listing(&pack));

    let folder = packing.unpacked(&pack);
    let location = Location::Path(folder.path().join("pack.toml"));
    let toml = fs::read(folder.path().join("pack.toml")).expect("pack.toml");
    let reader = PackwizPackReader::parse(location, &toml).expect("a pack");
    let mut read = format!("{:#?}\n", reader.pack());
    let index = reader
        .fetch_index(&packing.ctx.http)
        .await
        .expect("the index");
    for entry in index.entries() {
        writeln!(
            read,
            "{} {:?} {:?}",
            entry.path_from_pack(),
            entry.path(),
            entry.checksums().expect("checksums")
        )
        .expect("written");
        if entry.is_metafile() {
            let metafile = entry.read_metafile(&packing.ctx.http).await;
            writeln!(read, "{:#?}", metafile.expect("a metafile")).expect("written");
        }
    }
    expect_file!["fixtures/pack_bytes/packwiz_read.txt"].assert_eq(&read);
}

#[tokio::test]
async fn a_packweave_pack() {
    let packing = Packing::new().await;
    let files = packing.files().await;

    let pack = packweave::export(&packing.ctx, &target(TargetType::Packweave), &files)
        .await
        .expect("exported");

    expect_file!["fixtures/pack_bytes/packweave.txt"].assert_eq(&packing.listing(&pack));

    let folder = packing.unpacked(&pack);
    let location = Location::Path(folder.path().join("modpack.json"));
    let json = fs::read(folder.path().join("modpack.json")).expect("modpack.json");
    let reader = PackweavePackReader::parse(location, &json).expect("a pack");
    let index = reader
        .fetch_index(&packing.ctx.http)
        .await
        .expect("the index");
    let mut read = format!("{:#?}\n{index:#?}\n", reader.manifest());
    for file in &index.files {
        writeln!(
            read,
            "{} runs on {}, copied to {:?}",
            file.path,
            file.runs_on(),
            file.copied_to()
        )
        .expect("written");
        if file.content_type().is_some() {
            let content = reader.read_content(&packing.ctx.http, file).await;
            writeln!(read, "{:#?}", content.expect("content")).expect("written");
        }
    }
    expect_file!["fixtures/pack_bytes/packweave_read.txt"].assert_eq(&read);
}

#[tokio::test]
async fn an_unsup_pack_and_its_next_version() {
    let packing = Packing::new().await;
    let folder = packing.project.path("published");
    fs::create_dir_all(&folder).expect("a directory");
    let locked = target(TargetType::Unsup);

    let mut listing = String::new();
    let mut files = packing.files().await;
    for _ in 0..2 {
        let (version, output) = unsup::export(&packing.ctx, &locked, &files, &folder)
            .await
            .expect("exported");
        writeln!(listing, "{version:?}").expect("written");
        listing.push_str(&packing.listing(&output));
        for file in &output {
            let written = folder.join(file.path.to_string());
            fs::create_dir_all(written.parent().expect("a parent")).expect("a directory");
            fs::write(written, packing.bytes_of(file)).expect("written");
        }
        files.truncate(5);
        files.push(
            packing
                .loose("config/a.toml", Side::Client, "a = 2\n")
                .await,
        );
    }

    expect_file!["fixtures/pack_bytes/unsup.txt"].assert_eq(&listing);
}
