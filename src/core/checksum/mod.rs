use std::{collections::BTreeMap, fmt::Display, path::Path};

use digest::DynDigest;
use kdl::KdlNode;
use miette::Diagnostic;
use serde::{Deserialize, Serialize, Serializer};
use thiserror::Error;

use crate::core::{
    fs::{ChunkReader, FsError},
    kdl::{KdlMaybeRead, KdlWrite, Reader},
};

mod hasher;

pub use hasher::ChecksumHasher;

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChecksumAlgorithm {
    Sha1,
    Sha256,
    Sha512,
}

impl ChecksumAlgorithm {
    pub const ALL: [Self; 3] = [Self::Sha1, Self::Sha256, Self::Sha512];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|algorithm| algorithm.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
        }
    }

    pub fn digest_length(self) -> usize {
        match self {
            Self::Sha1 => 40,
            Self::Sha256 => 64,
            Self::Sha512 => 128,
        }
    }

    pub fn digest(self, bytes: &[u8]) -> String {
        let mut hasher = self.hasher();
        hasher.update(bytes);
        hex::encode(hasher.finalize())
    }

    pub fn hasher(self) -> Box<dyn DynDigest> {
        match self {
            Self::Sha1 => Box::<sha1::Sha1>::default(),
            Self::Sha256 => Box::<sha2::Sha256>::default(),
            Self::Sha512 => Box::<sha2::Sha512>::default(),
        }
    }

    pub async fn digest_file(self, path: &Path) -> Result<String, FsError> {
        let mut hasher = self.hasher();
        let mut reader = ChunkReader::open(path).await?;

        while let Some(chunk) = reader.next_chunk().await? {
            hasher.update(chunk);
        }

        Ok(hex::encode(hasher.finalize()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "BTreeMap<String, String>")]
pub struct Checksums(BTreeMap<ChecksumAlgorithm, String>);

#[derive(Debug, Error, Diagnostic)]
pub enum ChecksumsError {
    #[error("expected at least one checksum")]
    #[diagnostic(code(mcman::no_checksums))]
    Empty,

    #[error("a `{}` digest is {} hex characters, not `{digest}`", .algorithm.name(), .algorithm.digest_length())]
    #[diagnostic(code(mcman::invalid_digest))]
    InvalidDigest {
        algorithm: ChecksumAlgorithm,
        digest: String,
    },
}

impl TryFrom<BTreeMap<ChecksumAlgorithm, String>> for Checksums {
    type Error = ChecksumsError;

    fn try_from(digests: BTreeMap<ChecksumAlgorithm, String>) -> Result<Self, Self::Error> {
        if digests.is_empty() {
            return Err(ChecksumsError::Empty);
        }

        for (algorithm, digest) in &digests {
            check_digest(*algorithm, digest)?;
        }

        Ok(Self(digests))
    }
}

impl TryFrom<BTreeMap<String, String>> for Checksums {
    type Error = ChecksumsError;

    fn try_from(digests: BTreeMap<String, String>) -> Result<Self, Self::Error> {
        let known: BTreeMap<_, _> = digests
            .into_iter()
            .filter_map(|(name, digest)| Some((ChecksumAlgorithm::named(&name)?, digest)))
            .collect();

        Self::try_from(known)
    }
}

fn check_digest(algorithm: ChecksumAlgorithm, digest: &str) -> Result<(), ChecksumsError> {
    if digest.len() == algorithm.digest_length()
        && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Ok(());
    }

    Err(ChecksumsError::InvalidDigest {
        algorithm,
        digest: digest.to_owned(),
    })
}

impl Serialize for Checksums {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl KdlMaybeRead for Checksums {
    fn read_with(reader: &mut Reader) -> Option<Self> {
        let digests: BTreeMap<_, _> = ChecksumAlgorithm::ALL
            .into_iter()
            .filter_map(|algorithm| {
                read_digest(reader, algorithm).map(|digest| (algorithm, digest))
            })
            .collect();

        Self::try_from(digests).ok()
    }
}

fn read_digest(reader: &mut Reader, algorithm: ChecksumAlgorithm) -> Option<String> {
    let digest = reader.property(algorithm.name())?;

    match check_digest(algorithm, &digest) {
        Ok(()) => Some(digest),
        Err(error) => {
            reader.reject(error.to_string());
            None
        }
    }
}

impl KdlWrite for Checksums {
    fn write(&self, node: &mut KdlNode) {
        for (algorithm, digest) in self.iter() {
            node.push((algorithm.name(), digest));
        }
    }
}

impl Checksums {
    pub fn new(algorithm: ChecksumAlgorithm, digest: String) -> Result<Self, ChecksumsError> {
        check_digest(algorithm, &digest)?;
        Ok(Self(BTreeMap::from([(algorithm, digest)])))
    }

    pub fn of_bytes(algorithm: ChecksumAlgorithm, bytes: &[u8]) -> Self {
        Self(BTreeMap::from([(algorithm, algorithm.digest(bytes))]))
    }

    pub fn verify(&self, subject: impl Display, bytes: &[u8]) -> Result<(), ChecksumMismatch> {
        let (algorithm, _) = self.strongest();
        let found = Self::of_bytes(algorithm, bytes);

        match self.mismatch(subject, &found) {
            Some(mismatch) => Err(mismatch),
            None => Ok(()),
        }
    }

    pub fn mismatch(&self, subject: impl Display, found: &Checksums) -> Option<ChecksumMismatch> {
        let (algorithm, expected) = self.strongest();
        let digest = found.get(algorithm)?;

        if digest.eq_ignore_ascii_case(expected) {
            return None;
        }

        Some(ChecksumMismatch {
            subject: subject.to_string(),
            algorithm,
            expected: expected.to_owned(),
            found: digest.to_owned(),
        })
    }

    pub fn insert(
        &mut self,
        algorithm: ChecksumAlgorithm,
        digest: String,
    ) -> Result<(), ChecksumsError> {
        check_digest(algorithm, &digest)?;
        self.0.insert(algorithm, digest);
        Ok(())
    }

    pub fn merge(mut self, other: Checksums) -> Self {
        self.0.extend(other.0);
        self
    }

    pub fn get(&self, algorithm: ChecksumAlgorithm) -> Option<&str> {
        self.0.get(&algorithm).map(String::as_str)
    }

    pub fn strongest(&self) -> (ChecksumAlgorithm, &str) {
        self.0
            .last_key_value()
            .map(|(algorithm, digest)| (*algorithm, digest.as_str()))
            .expect("Checksums is never empty")
    }

    pub fn iter(&self) -> impl Iterator<Item = (ChecksumAlgorithm, &str)> {
        self.0
            .iter()
            .map(|(algorithm, digest)| (*algorithm, digest.as_str()))
    }
}

#[derive(Debug, Error, Diagnostic)]
#[error("`{subject}` has {} {found}, expected {expected}", .algorithm.name())]
#[diagnostic(code(mcman::checksum_mismatch))]
pub struct ChecksumMismatch {
    pub subject: String,
    pub algorithm: ChecksumAlgorithm,
    pub expected: String,
    pub found: String,
}
