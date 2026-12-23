//! The listener robots fetch bundles from: `GET /files/v1/{kind}/{sha256}`.
//! See ADR-087.
//!
//! It is a listener of its own rather than a route of the console surface: a
//! robot authenticates with its client certificate, signed by the same CA the
//! conduit broker trusts, while the console authenticates operators by token and
//! never asks for one. Every site service shares that CA, so the handshake alone
//! says only "one of ours"; a fetch is served to a certificate that names a robot.
//!
//! The bytes are addressed by their hash and never change, so a response may be
//! cached for good, and `Range` lets a robot on a dropped wireless link resume
//! where it stopped.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::connect_info::ConnectInfo;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::map_response;
use axum::response::Response;
use axum::routing::get;
use probe_rest::{ErrorBody, json_errors};
use probe_tls::TlsPeer;
use uuid::Uuid;

use crate::bundle_shelf::BundleShelf;

#[derive(Clone)]
struct Files {
    shelf: Arc<BundleShelf>,
    /// Serve only certificates that name a robot. Off only on a plaintext
    /// listener, which has no certificate to read.
    robots_only: bool,
}

/// The bundle routes over `shelf`. With `robots_only`, a caller whose certificate
/// names no robot is refused.
pub fn router(shelf: Arc<BundleShelf>, robots_only: bool) -> Router {
    Router::new()
        .route("/files/v1/{kind}/{hash}", get(fetch))
        .layer(map_response(json_errors))
        .with_state(Files { shelf, robots_only })
}

/// Serves the bundle routes on `listener` until the future is dropped. The caller
/// binds `listener`, so that an address already taken stops the start.
///
/// Over TLS the listener requires a client certificate signed by the client CA,
/// the trust the conduit broker uses; TLS without it is refused, since a
/// certificate is the only way a robot is told apart here.
///
/// # Errors
///
/// TLS without a client CA, or TLS material that does not load.
pub async fn serve_bundle_files(
    listener: tokio::net::TcpListener,
    transport: probe_tls::ServerTransport,
    shelf: Arc<BundleShelf>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    match transport {
        probe_tls::ServerTransport::Tls(material) => {
            if material.client_ca_pem.is_none() {
                return Err(format!(
                    "the bundle listener needs {} — robots are told apart only by their \
                     certificate, so it does not start with TLS but without mTLS",
                    probe_tls::ENV_CLIENT_CA
                )
                .into());
            }
            let config = probe_tls::rustls_server_config(&material)?;
            let listener = probe_tls::TlsListener::from_listener(listener, config)?;
            let app = router(shelf, true).into_make_service_with_connect_info::<TlsPeer>();
            axum::serve(listener, app).await?;
        }
        probe_tls::ServerTransport::Plaintext => {
            let app = router(shelf, false).into_make_service_with_connect_info::<TlsPeer>();
            axum::serve(listener, app).await?;
        }
    }
    Ok(())
}

async fn fetch(
    State(files): State<Files>,
    ConnectInfo(peer): ConnectInfo<TlsPeer>,
    Path((kind, hash)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let robot = peer
        .certificate
        .as_deref()
        .and_then(probe_tls::robot_tenant_of)
        .and_then(|tenant| Uuid::parse_str(&tenant).ok());
    if files.robots_only && robot.is_none() {
        tracing::warn!(peer = %peer.addr, %kind, %hash, "bundle fetch refused: the certificate names no robot");
        return refuse(
            StatusCode::FORBIDDEN,
            "the client certificate names no robot",
        );
    }
    let Some(bytes) = files.shelf.get(&kind, &hash) else {
        tracing::info!(?robot, peer = %peer.addr, %kind, %hash, "bundle fetch of a bundle not held");
        return refuse(StatusCode::NOT_FOUND, "the bundle is not held");
    };

    let len = bytes.len() as u64;
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| byte_range(v, len));
    let body = Bytes::from_owner(bytes);
    let (status, body, content_range) = match range {
        None => (StatusCode::OK, body, None),
        Some(Ok((first, last))) => (
            StatusCode::PARTIAL_CONTENT,
            body.slice(as_index(first)..=as_index(last)),
            Some(format!("bytes {first}-{last}/{len}")),
        ),
        Some(Err(Unsatisfiable)) => (
            StatusCode::RANGE_NOT_SATISFIABLE,
            Bytes::new(),
            Some(format!("bytes */{len}")),
        ),
    };
    tracing::info!(?robot, peer = %peer.addr, %kind, %hash, status = status.as_u16(), "bundle served");

    let mut response = if status == StatusCode::RANGE_NOT_SATISFIABLE {
        refuse(status, "the range names no byte of the bundle")
    } else {
        let mut response = Response::new(Body::from(body));
        *response.status_mut() = status;
        response
    };
    let out = response.headers_mut();
    out.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if status != StatusCode::RANGE_NOT_SATISFIABLE {
        out.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        out.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
        if let Ok(etag) = HeaderValue::from_str(&format!("\"{hash}\"")) {
            out.insert(header::ETAG, etag);
        }
    }
    if let Some(range) = content_range.and_then(|r| HeaderValue::from_str(&r).ok()) {
        out.insert(header::CONTENT_RANGE, range);
    }
    response
}

/// The error body under `status`; only a robot's agent reads these.
fn refuse(status: StatusCode, sentence: &str) -> Response {
    probe_rest::response(status, ErrorBody::new(sentence))
}

/// A `Range` that names no byte of the bundle: answered 416.
#[derive(Debug, PartialEq, Eq)]
struct Unsatisfiable;

/// The inclusive byte range a `Range` header asks of `len` bytes.
///
/// `None` = serve the whole bundle: no single byte range is asked (another unit,
/// several ranges, or a malformed header, which RFC 9110 lets a server ignore).
fn byte_range(value: &str, len: u64) -> Option<Result<(u64, u64), Unsatisfiable>> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (first, last) = spec.split_once('-')?;
    let (first, last) = (first.trim(), last.trim());
    let range = if first.is_empty() {
        // A suffix: the last `n` bytes.
        let n: u64 = last.parse().ok()?;
        if n == 0 || len == 0 {
            return Some(Err(Unsatisfiable));
        }
        (len.saturating_sub(n), len - 1)
    } else {
        let first: u64 = first.parse().ok()?;
        let last = if last.is_empty() {
            u64::MAX
        } else {
            last.parse().ok()?
        };
        if last < first {
            return None;
        }
        if first >= len {
            return Some(Err(Unsatisfiable));
        }
        (first, last.min(len - 1))
    };
    Some(Ok(range))
}

/// A byte offset as an index into bytes held in memory, which never exceed
/// `usize`.
fn as_index(offset: u64) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_names_the_bytes_asked_and_no_more() {
        assert_eq!(byte_range("bytes=0-3", 10), Some(Ok((0, 3))));
        assert_eq!(byte_range("bytes=4-", 10), Some(Ok((4, 9))));
        assert_eq!(byte_range("bytes=4-99", 10), Some(Ok((4, 9))), "clipped");
        assert_eq!(byte_range("bytes=-3", 10), Some(Ok((7, 9))), "suffix");
        assert_eq!(byte_range("bytes=-99", 10), Some(Ok((0, 9))));
        assert_eq!(byte_range("bytes=9-9", 10), Some(Ok((9, 9))));
    }

    #[test]
    fn a_range_past_the_end_is_unsatisfiable() {
        assert_eq!(byte_range("bytes=10-", 10), Some(Err(Unsatisfiable)));
        assert_eq!(byte_range("bytes=10-20", 10), Some(Err(Unsatisfiable)));
        assert_eq!(byte_range("bytes=-0", 10), Some(Err(Unsatisfiable)));
        assert_eq!(byte_range("bytes=0-", 0), Some(Err(Unsatisfiable)));
    }

    #[test]
    fn a_range_not_understood_serves_the_whole_bundle() {
        for value in [
            "items=0-3",
            "bytes=0-1,4-5",
            "bytes=5-2",
            "bytes=a-3",
            "bytes=3",
            "bytes=-",
        ] {
            assert_eq!(byte_range(value, 10), None, "{value}");
        }
    }
}
