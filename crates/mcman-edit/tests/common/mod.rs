use mcman_edit::{NewAddon, PinnedDownload, ProviderListing, ReleaseFile};
use mcman_io::checksum::{ChecksumAlgorithm, Checksums};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use mcman_types::Side;

pub fn modrinth_addon(
    name: &str,
    title: &str,
    project: &str,
    folder: &'static str,
    release: ReleaseFile,
) -> NewAddon {
    NewAddon {
        name: name.into(),
        title: title.into(),
        source: AddonSource::Modrinth(ModrinthAddon {
            id: name.into(),
            version: None,
            channel: None,
            loader: None,
            files: Vec::new(),
        }),
        side: Some(Side::Both),
        folder,
        version: Some(release.version_number),
        download: Some(PinnedDownload {
            file_name: release.file_name,
            url: release.url,
            checksums: Checksums::of_bytes(ChecksumAlgorithm::Sha512, release.sha512.as_bytes()),
            size: None,
            listing: ProviderListing::Modrinth {
                project: project.into(),
                version: release.version_id,
            },
        }),
    }
}
