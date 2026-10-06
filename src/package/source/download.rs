use kdl::KdlNode;

use crate::{
    core::{
        checksum::{ChecksumAlgorithm, Checksums},
        kdl::{KdlMaybeRead, KdlNamedNode, KdlRead, KdlWrite, Reader},
        relative_path::RelativePath,
    },
    package::Package,
    store::{ObjectFile, PackageId, Store, StoreError, StoredObject},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub url: String,
    pub path: RelativePath,
    pub checksums: Checksums,
    pub size: Option<u64>,
}

impl Download {
    pub async fn find_stored_object(
        &self,
        store: &Store,
    ) -> Result<Option<StoredObject>, StoreError> {
        let Some(objects) = store.read_package_record(&self.package_id()).await? else {
            return Ok(None);
        };
        let [file] = objects.as_slice() else {
            return Ok(None);
        };

        if !store.object_exists(&file.object.key).await? {
            return Ok(None);
        }

        Ok(Some(file.object.clone()))
    }

    pub async fn record_stored_object(
        &self,
        store: &Store,
        object: &StoredObject,
    ) -> Result<(), StoreError> {
        let file = ObjectFile {
            path: self.path.clone(),
            object: object.clone(),
            executable: false,
        };

        store
            .write_package_record(&self.package_id(), &[file])
            .await
    }

    fn package_id(&self) -> PackageId {
        Package::from(self.clone()).id()
    }
}

impl KdlNamedNode for Download {
    const NODE_NAME: &'static str = "download";
}

impl KdlRead for Download {
    fn read(reader: &mut Reader) -> Self {
        let url = reader.required_argument("url");
        let path = read_download_path(reader, &url);
        let checksums = Checksums::read_with(reader).unwrap_or_else(|| {
            reader.reject("a locked `download` needs a checksum".to_owned());
            Checksums::of_bytes(ChecksumAlgorithm::Sha256, &[])
        });
        let size = reader.unsigned_property("size");

        Self {
            url,
            path,
            checksums,
            size,
        }
    }
}

impl KdlWrite for Download {
    fn write(&self, node: &mut KdlNode) {
        node.push(self.url.as_str());
        write_download_path(node, &self.url, &self.path);
        self.checksums.write(node);
        if let Some(size) = self.size {
            node.push(("size", i128::from(size)));
        }
    }
}

pub(crate) fn read_download_path(reader: &mut Reader, url: &str) -> RelativePath {
    let path = reader
        .parsed_property("path")
        .or_else(|| file_name_in_url(url));

    if path.is_none() {
        reader.reject("`download` needs a `path` when its url has no file name".to_owned());
    }

    path.unwrap_or_default()
}

pub(crate) fn write_download_path(node: &mut KdlNode, url: &str, path: &RelativePath) {
    if file_name_in_url(url).as_ref() != Some(path) {
        node.push(("path", path.to_string()));
    }
}

fn file_name_in_url(url: &str) -> Option<RelativePath> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or_default();
    RelativePath::parse(name)
        .ok()
        .filter(|name| !name.is_root())
}
