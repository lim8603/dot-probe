//! Fetching a bundle the fleet names from its bundle listener: one `GET` over
//! the robot's mutual TLS, resumed with `Range` after the bytes already fetched.
//! See ADR-087.
//!
//! A fetch checks only what HTTP says. The bytes are checked against their hash
//! by the layout store that receives them. The connection goes through
//! `probe-net`, so a listener that is down fails the same way on every OS. See
//! ADR-092.

use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt as _, Empty};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response, StatusCode, Uri, header};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::ClientConfig;
use tokio_rustls::rustls::pki_types::ServerName;

/// How long the connection, its TLS handshake and the response head may take
/// together.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the body may go without a byte before the fetch stops.
const STALL_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a fetch stopped.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("bundle url `{url}`: {why}")]
    Url { url: String, why: String },
    #[error("{0}")]
    Connect(String),
    #[error("the fleet answered {0}")]
    Status(StatusCode),
    #[error("the bundle runs past the {0} bytes the fleet named")]
    TooLong(u64),
    #[error("{0}")]
    Transfer(String),
}

/// Fetches `url` into `bytes`, after the bytes already there, up to the `size`
/// the fleet named. `tls` is the robot's mutual TLS: an `https` URL needs it,
/// and a robot that has it fetches nothing in plaintext.
///
/// # Errors
/// Why the fetch stopped. `bytes` keeps what arrived, to resume from, unless
/// it cannot be resumed: the fleet sent the whole bundle again, refused the
/// range, or sent more than `size`; it is emptied then.
pub async fn fetch(
    tls: Option<&Arc<ClientConfig>>,
    url: &str,
    size: u64,
    bytes: &mut Vec<u8>,
) -> Result<(), FetchError> {
    let bad = |why: &str| FetchError::Url {
        url: url.to_owned(),
        why: why.to_owned(),
    };
    let uri: Uri = url.parse().map_err(|_| bad("not a URL"))?;
    let secure = match uri.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        _ => return Err(bad("neither https nor http")),
    };
    match (secure, tls) {
        (true, None) => return Err(bad("https needs the robot's TLS material")),
        (false, Some(_)) => return Err(bad("a robot with TLS material fetches over https only")),
        _ => {}
    }
    let authority = uri.authority().ok_or_else(|| bad("no host"))?.clone();
    let host = authority
        .host()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let port = authority
        .port_u16()
        .unwrap_or(if secure { 443 } else { 80 });
    let path = uri.path_and_query().map_or("/", |p| p.as_str());

    if bytes.len() as u64 >= size {
        bytes.clear();
    }
    let from = bytes.len();
    let mut request = Request::get(path).header(header::HOST, authority.as_str());
    if from > 0 {
        request = request.header(header::RANGE, format!("bytes={from}-"));
    }
    let request = request
        .body(Empty::<Bytes>::new())
        .map_err(|e| bad(&e.to_string()))?;

    let started = tokio::time::Instant::now();
    let target = format!("{}:{port}", authority.host());
    let stream = probe_net::dial(&target, ANSWER_TIMEOUT)
        .await
        .map_err(|e| FetchError::Connect(e.to_string()))?;
    let answer = async {
        match tls {
            Some(config) => {
                let name = ServerName::try_from(host.to_owned()).map_err(|_| bad("bad host"))?;
                let stream = TlsConnector::from(Arc::clone(config))
                    .connect(name, stream)
                    .await
                    .map_err(|e| FetchError::Connect(format!("TLS with {host}:{port}: {e}")))?;
                exchange(stream, request).await
            }
            None => exchange(stream, request).await,
        }
    };
    let response = tokio::time::timeout(ANSWER_TIMEOUT.saturating_sub(started.elapsed()), answer)
        .await
        .map_err(|_| FetchError::Connect(format!("{host}:{port} did not answer in time")))??;

    match response.status() {
        StatusCode::OK => bytes.clear(),
        StatusCode::PARTIAL_CONTENT if from > 0 && resumes_at(&response, from) => {}
        StatusCode::PARTIAL_CONTENT => {
            bytes.clear();
            return Err(FetchError::Transfer(format!(
                "the fleet sent a range that does not start at byte {from}"
            )));
        }
        status => {
            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                bytes.clear();
            }
            return Err(FetchError::Status(status));
        }
    }

    let mut body = response.into_body();
    loop {
        let frame = tokio::time::timeout(STALL_TIMEOUT, body.frame())
            .await
            .map_err(|_| FetchError::Transfer("the fleet stopped sending".to_owned()))?;
        let Some(frame) = frame else { break };
        let frame = frame.map_err(|e| FetchError::Transfer(e.to_string()))?;
        if let Ok(data) = frame.into_data() {
            if (bytes.len() + data.len()) as u64 > size {
                bytes.clear();
                return Err(FetchError::TooLong(size));
            }
            bytes.extend_from_slice(&data);
        }
    }
    if bytes.len() as u64 == size {
        Ok(())
    } else {
        Err(FetchError::Transfer(format!(
            "the body ended at {} of {size} bytes",
            bytes.len()
        )))
    }
}

/// Sends `request` over `stream` and returns the response head; the
/// connection is driven on a task of its own until the body is read.
async fn exchange<S>(
    stream: S,
    request: Request<Empty<Bytes>>,
) -> Result<Response<Incoming>, FetchError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|e| FetchError::Connect(format!("HTTP: {e}")))?;
    tokio::spawn(connection);
    sender
        .send_request(request)
        .await
        .map_err(|e| FetchError::Transfer(e.to_string()))
}

/// Whether a partial response starts at byte `from`, as `Content-Range` says.
fn resumes_at(response: &Response<Incoming>, from: usize) -> bool {
    response
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes "))
        .and_then(|v| v.split_once('-'))
        .is_some_and(|(start, _)| start.parse() == Ok(from))
}

#[cfg(test)]
mod tests;
