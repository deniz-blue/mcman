use kdl::KdlNode;

use crate::{
    core::{
        checksum::Checksums,
        kdl::{KdlMaybeRead, KdlRead, KdlVariant, KdlWrite, Reader},
        relative_path::RelativePath,
    },
    package::source::download::{read_download_path, write_download_path},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadAddon {
    pub url: String,
    pub path: RelativePath,
    pub checksums: Option<Checksums>,
    pub size: Option<u64>,
}

impl KdlVariant for DownloadAddon {
    const TYPE_NAME: &'static str = "download";
}

impl KdlRead for DownloadAddon {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument("url");
        let path = read_download_path(reader, &url);

        Self {
            url,
            path,
            checksums: Checksums::read_with(reader),
            size: reader.unsigned_property("size"),
        }
    }
}

impl KdlWrite for DownloadAddon {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        write_download_path(node, &self.url, &self.path);
        if let Some(checksums) = &self.checksums {
            checksums.write(node);
        }
        if let Some(size) = self.size {
            node.push(("size", i128::from(size)));
        }
    }
}
