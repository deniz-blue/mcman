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
    pack: PackwizPack,
}

pub struct PackwizIndexReader {
    location: Location,
    directory_from_pack: RelativePath,
    index: PackwizIndex,
}

pub struct PackwizEntry<'a> {
    reader: &'a PackwizIndexReader,
    file: &'a PackwizFile,
}

impl PackwizPackReader {
    pub fn parse(location: Location, bytes: &[u8]) -> Result<Self, PackwizError> {
        let pack = location.parse_toml(bytes)?;

        Ok(Self { location, pack })
    }

    pub async fn fetch_index(
        self,
        http: &ClientWithMiddleware,
    ) -> Result<PackwizIndexReader, PackwizError> {
        let reference = &self.pack.index;
        let location = self.location.join(&reference.file.to_string())?;
        let bytes = location.read_bytes(http).await?;

        Checksums::new(reference.hash_format, reference.hash.clone())
            .map_err(PackwizError::invalid_checksums(&self.location))?
            .verify(&location, &bytes)?;
        let index: PackwizIndex = location.parse_toml(&bytes)?;

        Ok(PackwizIndexReader {
            location,
            directory_from_pack: reference.file.parent().unwrap_or_default(),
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

    pub fn path_from_pack(&self) -> RelativePath {
        self.reader.directory_from_pack.join(&self.file.file)
    }

    pub fn is_metafile(&self) -> bool {
        self.file.metafile
    }

    pub fn checksums(&self) -> Result<Checksums, PackwizError> {
        Checksums::new(self.reader.index.hash_format, self.file.hash.clone())
            .map_err(PackwizError::invalid_checksums(&self.reader.location))
    }

    pub async fn read_metafile(
        &self,
        http: &ClientWithMiddleware,
    ) -> Result<PackwizMetafile, PackwizError> {
        let location = self.reader.location.join(&self.file.file.to_string())?;
        let bytes = location.read_bytes(http).await?;

        self.checksums()?.verify(&location, &bytes)?;

        Ok(location.parse_toml(&bytes)?)
    }
}
