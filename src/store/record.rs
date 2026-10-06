use std::path::PathBuf;

use kdl::KdlNode;

use crate::{
    core::{
        fs::{read_text_if_exists, write_atomically},
        kdl::{push_children, reject_node, KdlNamedNode, KdlRead, KdlWrite, Reader},
    },
    store::{paths, ObjectFile, PackageId, Store, StoreError},
};

const RECORD_NODES: &[&str] = &[ObjectFile::NODE_NAME];

#[derive(Default)]
struct PackageRecord {
    objects: Vec<ObjectFile>,
}

impl Store {
    pub async fn read_package_record(
        &self,
        id: &PackageId,
    ) -> Result<Option<Vec<ObjectFile>>, StoreError> {
        let Some(text) = read_text_if_exists(&self.package_record_path(id)).await? else {
            return Ok(None);
        };

        Ok(PackageRecord::parse_from_str(&id.to_string(), &text)
            .ok()
            .map(|record| record.objects))
    }

    pub async fn write_package_record(
        &self,
        id: &PackageId,
        objects: &[ObjectFile],
    ) -> Result<(), StoreError> {
        let record = PackageRecord {
            objects: objects.to_vec(),
        };

        Ok(write_atomically(
            &self.package_record_path(id),
            record.to_kdl_str().as_bytes(),
        )
        .await?)
    }

    fn package_record_path(&self, id: &PackageId) -> PathBuf {
        paths::packages(&self.path).join(format!("{id}.kdl"))
    }
}

impl KdlRead for PackageRecord {
    fn read(reader: &mut Reader) -> Self {
        let mut record = Self::default();

        for node in reader.children() {
            let errors = reader.errors();

            match node.name().value() {
                ObjectFile::NODE_NAME => record.objects.push(ObjectFile::read_node(node, errors)),
                _ => reject_node(node, errors, RECORD_NODES),
            }
        }

        record
    }
}

impl KdlWrite for PackageRecord {
    fn write(&self, node: &mut KdlNode) {
        push_children(node, ObjectFile::NODE_NAME, &self.objects);
    }
}
