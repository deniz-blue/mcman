use reqwest_middleware::ClientWithMiddleware;

use crate::{
    core::{checksum::Checksums, location::Location, relative_path::RelativePath},
    modpack::packwiz::{
        error::PackwizError,
        metafile::PackwizMetafile,
        pack::{PackwizFile, PackwizIndex, PackwizPack},
    },
};

pub struct PackwizPackReader {
    location: Location,
    bytes: Vec<u8>,
    pub pack: PackwizPack,
}

pub struct PackwizIndexReader {
    location: Location,
    pub pack: PackwizPack,
    index: PackwizIndex,
}

pub struct PackwizEntry<'a> {
    reader: &'a PackwizIndexReader,
    file: &'a PackwizFile,
}

pub enum PackwizContent {
    Metafile(PackwizMetafile),
    File(Vec<u8>),
}

impl PackwizPackReader {
    pub async fn open(
        http: &ClientWithMiddleware,
        location: Location,
    ) -> Result<Self, PackwizError> {
        let bytes = location.read_bytes(http).await?;
        let pack = location.parse_toml(&bytes)?;

        Ok(Self {
            location,
            bytes,
            pack,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub async fn fetch_index(
        self,
        http: &ClientWithMiddleware,
    ) -> Result<PackwizIndexReader, PackwizError> {
        let reference = &self.pack.index;
        let location = self.location.join(&reference.file.to_string())?;
        let bytes = location.read_bytes(http).await?;

        Checksums::new(reference.hash_format, reference.hash.clone()).verify(&location, &bytes)?;
        let index: PackwizIndex = location.parse_toml(&bytes)?;

        Ok(PackwizIndexReader {
            location,
            pack: self.pack,
            index,
        })
    }
}

impl PackwizIndexReader {
    pub fn entries(&self) -> impl Iterator<Item = PackwizEntry<'_>> {
        self.index
            .files
            .iter()
            .map(|file| PackwizEntry { reader: self, file })
    }
}

impl PackwizEntry<'_> {
    pub fn path(&self) -> &RelativePath {
        &self.file.file
    }

    pub async fn read(&self, http: &ClientWithMiddleware) -> Result<PackwizContent, PackwizError> {
        let location = self.reader.location.join(&self.file.file.to_string())?;
        let bytes = location.read_bytes(http).await?;

        Checksums::new(self.reader.index.hash_format, self.file.hash.clone())
            .verify(&location, &bytes)?;

        if self.file.metafile {
            return Ok(PackwizContent::Metafile(location.parse_toml(&bytes)?));
        }

        Ok(PackwizContent::File(bytes))
    }
}
