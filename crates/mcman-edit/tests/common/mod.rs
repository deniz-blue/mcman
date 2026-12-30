use mcman_edit::{NewAddon, ReleaseFile};
use mcman_io::{
    checksum::{ChecksumAlgorithm, Checksums},
    relative_path::RelativePath,
};
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonSource},
    package::source::{download::Download, modrinth::ModrinthOrigin},
};
use mcman_types::Side;

pub fn modrinth_addon(
    name: &str,
    title: &str,
    project: &str,
    folder: &'static str,
    release: ReleaseFile,
) -> NewAddon {
    NewAddon {
        title: title.into(),
        source: AddonSource::Modrinth(ModrinthAddon::new(name, None)),
        side: Some(Side::Both),
        folder,
        version: Some(release.version_number),
        download: Some(Download {
            url: release.url,
            path: RelativePath::parse(&release.file_name).unwrap(),
            checksums: Checksums::of_bytes(ChecksumAlgorithm::Sha512, release.sha512.as_bytes()),
            size: None,
            modrinth: Some(ModrinthOrigin {
                project_id: project.into(),
                project_slug: Some(name.into()),
                project_title: title.into(),
                version_id: release.version_id,
            }),
            curseforge: None,
        }),
    }
}
