use std::{path::PathBuf, time::Duration};

use bytes::Bytes;
use http_cache_reqwest::{CACacheManager, Cache, CacheMode, HttpCache, HttpCacheOptions};
use miette::Diagnostic;
use reqwest_middleware::{ClientBuilder, ClientWithMiddleware};
use reqwest_retry::{policies::ExponentialBackoff, RetryTransientMiddleware};
use thiserror::Error;

use crate::core::checksum::{ChecksumAlgorithm, ChecksumHasher, Checksums};

pub fn create_base_http_client() -> ClientWithMiddleware {
    ClientBuilder::new(inner_client())
        .with(RetryTransientMiddleware::new_with_policy(retry_policy()))
        .build()
}

pub fn create_cached_http_client(cache: PathBuf) -> ClientWithMiddleware {
    ClientBuilder::new(inner_client())
        .with(Cache(HttpCache {
            mode: CacheMode::Default,
            manager: CACacheManager::new(cache, false),
            options: HttpCacheOptions::default(),
        }))
        .with(RetryTransientMiddleware::new_with_policy(retry_policy()))
        .build()
}

fn inner_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(format!(
            "mcman/{} (https://github.com/deniz-blue/mcman)",
            env!("CARGO_PKG_VERSION")
        ))
        .pool_max_idle_per_host(10)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
        .expect("Failed to build base reqwest client")
}

fn retry_policy() -> ExponentialBackoff {
    ExponentialBackoff::builder().build_with_max_retries(3)
}

#[derive(Debug, Error, Diagnostic)]
pub enum DownloadError {
    #[error("could not download `{url}`")]
    #[diagnostic(code(mcman::download_request))]
    Request {
        url: String,
        #[source]
        source: reqwest_middleware::Error,
    },

    #[error("could not read the download from `{url}`")]
    #[diagnostic(code(mcman::download_read))]
    Read {
        url: String,
        #[source]
        source: reqwest::Error,
    },

    #[error("`{url}` is {received} bytes, expected {expected}")]
    #[diagnostic(code(mcman::download_size))]
    Size {
        url: String,
        expected: u64,
        received: u64,
    },
}

pub struct DownloadBody {
    url: String,
    response: reqwest::Response,
    expected_size: Option<u64>,
    total: Option<u64>,
    received: u64,
    hasher: ChecksumHasher,
}

impl DownloadBody {
    pub async fn open<const N: usize>(
        http: &ClientWithMiddleware,
        url: &str,
        expected_size: Option<u64>,
        algorithms: [ChecksumAlgorithm; N],
    ) -> Result<Self, DownloadError> {
        let request = |source| DownloadError::Request {
            url: url.to_owned(),
            source,
        };
        let response = http
            .get(url)
            .send()
            .await
            .map_err(request)?
            .error_for_status()
            .map_err(|source| request(source.into()))?;

        Ok(Self {
            url: url.to_owned(),
            total: expected_size.or_else(|| response.content_length()),
            response,
            expected_size,
            received: 0,
            hasher: ChecksumHasher::new(algorithms),
        })
    }

    pub fn total(&self) -> Option<u64> {
        self.total
    }

    pub fn received(&self) -> u64 {
        self.received
    }

    pub async fn next_chunk(&mut self) -> Result<Option<Bytes>, DownloadError> {
        let chunk = self
            .response
            .chunk()
            .await
            .map_err(|source| DownloadError::Read {
                url: self.url.clone(),
                source,
            })?;

        if let Some(chunk) = &chunk {
            self.received += chunk.len() as u64;
            self.hasher.update(chunk);
        }

        Ok(chunk)
    }

    pub fn finish(self) -> Result<(Checksums, u64), DownloadError> {
        match self.expected_size {
            Some(expected) if expected != self.received => Err(DownloadError::Size {
                url: self.url,
                expected,
                received: self.received,
            }),
            _ => Ok((self.hasher.finish(), self.received)),
        }
    }
}
