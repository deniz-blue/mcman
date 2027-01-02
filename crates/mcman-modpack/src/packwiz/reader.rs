use mcman_io::{checksum::Checksums, location::Location, relative_path::RelativePath};
use reqwest_middleware::ClientWithMiddleware;
use serde::de::DeserializeOwned;

use crate::packwiz::{
    error::PackwizError,
    metafile::{PackwizDownloadMethod, PackwizDownloadMode, PackwizListedMetafile},
    pack::{PackwizFile, PackwizIndex, PackwizPack},
};

pub struct PackwizPackReader {
    location: Location,
    pack: PackwizPack,
}

pub struct PackwizIndexReader {
    pack_location: Location,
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
        location.check_stays_in_its_folder()?;
        let pack = parse_toml(&location, bytes)?;

        Ok(Self { location, pack })
    }

    pub fn pack(&self) -> &PackwizPack {
        &self.pack
    }

    pub async fn fetch_index(
        self,
        http: &ClientWithMiddleware,
    ) -> Result<PackwizIndexReader, PackwizError> {
        let reference = &self.pack.index;
        let location = self.location.file_beside(&reference.file.to_string())?;
        let bytes = location.read_bytes(http).await?;

        Checksums::new(reference.hash_format, reference.hash.clone())
            .map_err(PackwizError::invalid_checksums(&self.location))?
            .verify(&location, &bytes)?;
        let index: PackwizIndex = parse_toml(&location, &bytes)?;

        Ok(PackwizIndexReader {
            pack_location: self.location,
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
    ) -> Result<PackwizListedMetafile, PackwizError> {
        let location = self
            .reader
            .pack_location
            .file_beside(&self.path_from_pack().to_string())?;
        let bytes = location.read_bytes(http).await?;

        self.checksums()?.verify(&location, &bytes)?;

        PackwizListedMetafile::parse(&location, &bytes)
    }
}

impl PackwizListedMetafile {
    pub fn parse(location: &Location, bytes: &[u8]) -> Result<Self, PackwizError> {
        let method: PackwizDownloadMethod = parse_toml(location, bytes)?;
        match method.download.mode {
            PackwizDownloadMode::CurseForge => parse_toml(location, bytes).map(Self::OnCurseForge),
            PackwizDownloadMode::Url => parse_toml(location, bytes).map(Self::ByUrl),
            PackwizDownloadMode::Other(mode) => Err(PackwizError::UnsupportedDownloadMode {
                location: location.to_string(),
                name: method.name,
                mode,
            }),
        }
    }

    pub fn filename(&self) -> &RelativePath {
        match self {
            Self::ByUrl(metafile) => &metafile.filename,
            Self::OnCurseForge(metafile) => &metafile.filename,
        }
    }
}

pub fn metafile_name(metafile: &RelativePath) -> Option<&str> {
    metafile
        .file_name()?
        .strip_suffix(".pw.toml")
        .or_else(|| metafile.file_stem())
}

fn parse_toml<T: DeserializeOwned>(location: &Location, bytes: &[u8]) -> Result<T, PackwizError> {
    let text = std::str::from_utf8(bytes).map_err(|source| PackwizError::Utf8 {
        location: location.clone(),
        source,
    })?;

    toml::from_str(text).map_err(|source| PackwizError::Toml {
        location: location.clone(),
        source: Box::new(source),
    })
}
