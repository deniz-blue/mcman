use std::fmt::Display;

use bytes::Bytes;
use reqwest::{Method, Response, StatusCode};
use reqwest_middleware::{ClientWithMiddleware, RequestBuilder};
use serde::{de::DeserializeOwned, Serialize};

use crate::ApiError;

macro_rules! client_of {
    ($client:ident, $base_url:ident) => {
        pub struct $client {
            service: $crate::service::Service,
        }

        impl $client {
            pub fn new(http: reqwest_middleware::ClientWithMiddleware) -> Self {
                Self::with_base_url(http, $base_url)
            }

            pub fn with_base_url(
                http: reqwest_middleware::ClientWithMiddleware,
                base_url: impl Into<String>,
            ) -> Self {
                Self {
                    service: $crate::service::Service::new(http, base_url),
                }
            }
        }
    };
}

pub struct Service {
    pub http: ClientWithMiddleware,
    pub base_url: String,
}

impl Service {
    pub fn new(http: ClientWithMiddleware, base_url: impl Into<String>) -> Self {
        Self {
            http,
            base_url: base_url.into(),
        }
    }

    pub fn url(&self, path: impl Display) -> String {
        format!("{}/{path}", self.base_url)
    }

    pub fn get(&self, path: impl Display) -> Call {
        Call::new(&self.http, Method::GET, self.url(path))
    }

    pub fn post(&self, path: impl Display) -> Call {
        Call::new(&self.http, Method::POST, self.url(path))
    }
}

pub struct Call {
    url: String,
    request: RequestBuilder,
}

impl Call {
    pub fn new(http: &ClientWithMiddleware, method: Method, url: impl Into<String>) -> Self {
        let url = url.into();
        let request = http.request(method, &url);

        Self { url, request }
    }

    pub fn query(self, query: &(impl Serialize + ?Sized)) -> Self {
        self.with(|request| request.query(query))
    }

    pub fn with(mut self, change: impl FnOnce(RequestBuilder) -> RequestBuilder) -> Self {
        self.request = change(self.request);
        self
    }

    pub async fn send(self) -> Result<Answer, ApiError> {
        let Self { url, request } = self;

        match request.send().await {
            Ok(response) => Ok(Answer { url, response }),
            Err(source) => Err(request_failed(url, source)),
        }
    }

    pub async fn json<T: DeserializeOwned>(self) -> Result<T, ApiError> {
        self.send().await?.successful()?.json().await
    }

    pub async fn json_if_found<T: DeserializeOwned>(self) -> Result<Option<T>, ApiError> {
        match self.send().await?.found()? {
            Some(answer) => answer.json().await.map(Some),
            None => Ok(None),
        }
    }

    pub async fn text(self) -> Result<String, ApiError> {
        self.send().await?.successful()?.text().await
    }

    pub async fn text_if_found(self) -> Result<Option<String>, ApiError> {
        match self.send().await?.found()? {
            Some(answer) => answer.text().await.map(Some),
            None => Ok(None),
        }
    }

    pub async fn bytes(self) -> Result<Bytes, ApiError> {
        let Answer { url, response } = self.send().await?.successful()?;

        response
            .bytes()
            .await
            .map_err(|source| request_failed(url, source))
    }
}

pub struct Answer {
    pub url: String,
    pub response: Response,
}

impl Answer {
    pub fn successful(self) -> Result<Self, ApiError> {
        match self.response.error_for_status_ref() {
            Ok(_) => Ok(self),
            Err(source) => Err(request_failed(self.url, source)),
        }
    }

    pub fn found(self) -> Result<Option<Self>, ApiError> {
        match self.response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            _ => self.successful().map(Some),
        }
    }

    pub async fn accepted(self, secret: &str) -> Result<Self, ApiError> {
        let status = self.response.status();
        if status.is_success() {
            return Ok(self);
        }
        let answer = self.response.text().await.unwrap_or_default();
        let answer = if secret.is_empty() {
            answer
        } else {
            answer.replace(secret, "…")
        };

        Err(ApiError::Refused {
            url: self.url,
            status,
            answer: answer.chars().take(500).collect(),
        })
    }

    pub async fn json<T: DeserializeOwned>(self) -> Result<T, ApiError> {
        let url = self.url;

        self.response
            .json()
            .await
            .map_err(|source| ApiError::Json { url, source })
    }

    pub async fn text(self) -> Result<String, ApiError> {
        let url = self.url;

        self.response
            .text()
            .await
            .map_err(|source| request_failed(url, source))
    }
}

fn request_failed(url: String, source: impl Into<reqwest_middleware::Error>) -> ApiError {
    ApiError::Request {
        url,
        source: source.into(),
    }
}
