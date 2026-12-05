use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use async_trait::async_trait;
use bytes::Bytes;
use http::Extensions;
use http_body::{Body, Frame, SizeHint};
use reqwest::{Request, Response, ResponseBuilderExt};
use reqwest_middleware::{Middleware, Next};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Clone, Debug)]
pub struct RequestLimit(Arc<Semaphore>);

impl RequestLimit {
    pub fn new(requests_in_flight: usize) -> Self {
        Self(Arc::new(Semaphore::new(requests_in_flight)))
    }
}

#[async_trait]
impl Middleware for RequestLimit {
    async fn handle(
        &self,
        request: Request,
        extensions: &mut Extensions,
        next: Next<'_>,
    ) -> reqwest_middleware::Result<Response> {
        let permit = Arc::clone(&self.0)
            .acquire_owned()
            .await
            .expect("the semaphore is never closed");
        let response = next.run(request, extensions).await?;

        // reqwest-retry keeps a failed response alive while it waits to try again.
        if !response.status().is_success() {
            return Ok(response);
        }

        Ok(hold_until_body_is_dropped(response, permit))
    }
}

fn hold_until_body_is_dropped(response: Response, permit: OwnedSemaphorePermit) -> Response {
    let url = response.url().clone();
    let (mut parts, body) = http::Response::<reqwest::Body>::from(response).into_parts();
    // `reqwest::Response` loses its url as an `http::Response`, and takes one back only from the
    // extension this builder method sets.
    let (with_url, ()) = http::Response::builder()
        .url(url)
        .body(())
        .expect("a response with only a url always builds")
        .into_parts();
    parts.extensions.extend(with_url.extensions);
    let body = reqwest::Body::wrap(BodyHoldingPermit {
        body,
        _permit: permit,
    });

    Response::from(http::Response::from_parts(parts, body))
}

struct BodyHoldingPermit {
    body: reqwest::Body,
    _permit: OwnedSemaphorePermit,
}

impl Body for BodyHoldingPermit {
    type Data = Bytes;
    type Error = reqwest::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, reqwest::Error>>> {
        Pin::new(&mut self.body).poll_frame(context)
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}
