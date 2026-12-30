use std::{path::PathBuf, time::Duration};

use async_trait::async_trait;
use bytes::Bytes;
use http::{header::HeaderName, Extensions, HeaderValue};
use http_cache_reqwest::{
    CACacheManager, Cache, CacheMode, CacheOptions, HttpCache, HttpCacheOptions,
};
use miette::Diagnostic;
use reqwest::{Request, Response};
use reqwest_middleware::{ClientBuilder, ClientWithMiddleware, Middleware, Next};
use reqwest_retry::{policies::ExponentialBackoff, RetryTransientMiddleware};
use thiserror::Error;

use crate::{
    checksum::{ChecksumAlgorithm, ChecksumHasher, ChecksumMismatch, Checksums},
    request_limit::RequestLimit,
};

pub fn create_base_http_client(limit: RequestLimit) -> ClientWithMiddleware {
    ClientBuilder::new(inner_client())
        .with(RetryTransientMiddleware::new_with_policy(retry_policy()))
        .with(limit)
        .build()
}

pub fn create_cached_http_client(cache: PathBuf, limit: RequestLimit) -> ClientWithMiddleware {
    ClientBuilder::new(inner_client())
        .with(Cache(HttpCache {
            mode: CacheMode::Default,
            manager: CACacheManager::new(cache, false),
            options: HttpCacheOptions {
                // GitHub marks an answer to a token `private`, which a shared cache may not keep.
                cache_options: Some(CacheOptions {
                    shared: false,
                    ..CacheOptions::default()
                }),
                ..HttpCacheOptions::default()
            },
        }))
        .with(RetryTransientMiddleware::new_with_policy(retry_policy()))
        .with(limit)
        .build()
}

struct SecretHeader {
    name: HeaderName,
    value: String,
}

#[async_trait]
impl Middleware for SecretHeader {
    async fn handle(
        &self,
        mut request: Request,
        extensions: &mut Extensions,
        next: Next<'_>,
    ) -> reqwest_middleware::Result<Response> {
        let mut value =
            HeaderValue::from_str(&self.value).map_err(reqwest_middleware::Error::middleware)?;
        value.set_sensitive(true);
        request.headers_mut().insert(self.name.clone(), value);

        next.run(request, extensions).await
    }
}

// The HTTP cache writes each request's headers to disk, but not those a later layer adds.
pub fn with_secret_header(
    http: ClientWithMiddleware,
    name: HeaderName,
    value: String,
) -> ClientWithMiddleware {
    ClientBuilder::from_client(http)
        .with(SecretHeader { name, value })
        .build()
}

pub fn create_publishing_http_client() -> ClientWithMiddleware {
    let client = client_builder()
        .build()
        .expect("Failed to build publishing reqwest client");

    ClientBuilder::new(client).build()
}

fn inner_client() -> reqwest::Client {
    // reqwest counts a read timeout from the start of a request, which a long upload outlasts, so
    // only the downloading clients have one.
    client_builder()
        .read_timeout(Duration::from_secs(30))
        .build()
        .expect("Failed to build base reqwest client")
}

fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(format!(
            "mcman/{} (https://github.com/deniz-blue/mcman)",
            env!("CARGO_PKG_VERSION")
        ))
        .pool_max_idle_per_host(10)
        .connect_timeout(Duration::from_secs(10))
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

    #[error(transparent)]
    #[diagnostic(transparent)]
    Checksum(Box<ChecksumMismatch>),
}

#[derive(Clone, Debug)]
pub struct DownloadedBody {
    pub checksums: Checksums,
    pub size: u64,
}

pub struct DownloadBody {
    url: String,
    response: reqwest::Response,
    expected_size: Option<u64>,
    expected_checksums: Option<Checksums>,
    total: Option<u64>,
    received: u64,
    hasher: ChecksumHasher,
}

impl DownloadBody {
    pub async fn open(
        http: &ClientWithMiddleware,
        url: &str,
        expected_size: Option<u64>,
        expected_checksums: Option<&Checksums>,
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
            expected_checksums: expected_checksums.cloned(),
            received: 0,
            hasher: ChecksumHasher::new(ChecksumAlgorithm::ALL),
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

    pub fn finish(self) -> Result<DownloadedBody, DownloadError> {
        if let Some(expected) = self.expected_size.filter(|size| *size != self.received) {
            return Err(DownloadError::Size {
                url: self.url,
                expected,
                received: self.received,
            });
        }

        let found = self.hasher.finish();
        let mismatch = self
            .expected_checksums
            .and_then(|expected| expected.mismatch(&self.url, &found));

        match mismatch {
            Some(mismatch) => Err(DownloadError::Checksum(Box::new(mismatch))),
            None => Ok(DownloadedBody {
                checksums: found,
                size: self.received,
            }),
        }
    }
}
