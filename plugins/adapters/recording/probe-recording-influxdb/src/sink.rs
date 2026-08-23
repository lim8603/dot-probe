//! [`InfluxSink`] — a [`RecordingSink`] that writes `InfluxDB` v2 line
//! protocol over HTTP.
//!
//! Targets the `InfluxDB` v2 write API
//! (`POST /api/v2/write?org=…&bucket=…&precision=ms`) with a
//! `Authorization: Token …` header. The robot-local `InfluxDB` is reached
//! over plain HTTP (`http://localhost:8086`), so no TLS backend is pulled
//! in — `reqwest` is built with `default-features = false`.

use std::time::Duration;

use probe_recording::{RecordPoint, RecordingError, RecordingSink};

use crate::line_protocol;

/// Default request timeout — bounds every write so a hung `InfluxDB` can
/// never block the recording task (or, on shutdown, the whole process).
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Connection settings for an `InfluxDB` v2 write endpoint.
#[derive(Debug, Clone)]
pub struct InfluxConfig {
    /// Base URL, e.g. `http://localhost:8086` (no trailing slash needed).
    pub url: String,
    /// Target organization.
    pub org: String,
    /// Target bucket.
    pub bucket: String,
    /// API token (sent as `Authorization: Token <token>`).
    pub token: String,
    /// Write precision (`ms`, `s`, `us`, `ns`). Records carry millisecond
    /// timestamps, so `ms` is the natural default.
    pub precision: String,
    /// Per-request timeout applied to the default client (see [`DEFAULT_TIMEOUT`]).
    pub timeout: Duration,
}

impl InfluxConfig {
    /// Build a config with `precision = "ms"` and the default timeout.
    #[must_use]
    pub fn new(
        url: impl Into<String>,
        org: impl Into<String>,
        bucket: impl Into<String>,
        token: impl Into<String>,
    ) -> Self {
        Self {
            url: url.into(),
            org: org.into(),
            bucket: bucket.into(),
            token: token.into(),
            precision: "ms".to_owned(),
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

/// A [`RecordingSink`] backed by the `InfluxDB` v2 HTTP write API.
#[derive(Debug, Clone)]
pub struct InfluxSink {
    client: reqwest::Client,
    write_url: String,
    /// Pre-built `Authorization` header value, computed once.
    auth: String,
}

impl InfluxSink {
    /// Build a sink with a timeout-bounded HTTP client.
    #[must_use]
    pub fn new(config: InfluxConfig) -> Self {
        // A bounded request timeout is essential: without it a hung InfluxDB
        // would block the recording task's flush forever, and on shutdown
        // would hang RobotProcess::shutdown(). Fall back to a default client
        // only if the builder somehow fails (it does not for a timeout).
        let client = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self::with_client(client, config)
    }

    /// Build a sink with a caller-supplied HTTP client (which SHOULD carry
    /// its own timeout).
    #[must_use]
    pub fn with_client(client: reqwest::Client, config: InfluxConfig) -> Self {
        let InfluxConfig {
            url,
            org,
            bucket,
            token,
            precision,
            ..
        } = config;
        let base = url.trim_end_matches('/');
        // Percent-encode the query components — org / bucket names may contain
        // characters that are reserved in a query string (space, '&', '#', …).
        let write_url = format!(
            "{base}/api/v2/write?org={}&bucket={}&precision={}",
            encode_query(&org),
            encode_query(&bucket),
            encode_query(&precision),
        );
        Self {
            client,
            write_url,
            auth: format!("Token {token}"),
        }
    }
}

#[async_trait::async_trait]
impl RecordingSink for InfluxSink {
    async fn write(&self, points: &[RecordPoint]) -> Result<(), RecordingError> {
        if points.is_empty() {
            return Ok(());
        }
        // Encode per-point so one malformed point (NaN field, line break, …)
        // is skipped — not the whole batch. Best-effort: skipped points are
        // logged, the valid remainder is still written.
        let mut body = String::new();
        let mut skipped = 0_usize;
        for p in points {
            match line_protocol::encode_point(p) {
                Ok(line) => {
                    body.push_str(&line);
                    body.push('\n');
                }
                Err(e) => {
                    skipped += 1;
                    tracing::warn!(
                        error = %e,
                        measurement = %p.measurement,
                        "InfluxDB: skipping malformed record point",
                    );
                }
            }
        }
        if skipped > 0 {
            tracing::warn!(
                skipped,
                total = points.len(),
                "InfluxDB: dropped malformed points"
            );
        }
        if body.is_empty() {
            // Every point was malformed — nothing valid to send.
            return Ok(());
        }

        let response = self
            .client
            .post(&self.write_url)
            .header("Authorization", &self.auth)
            .header("Content-Type", "text/plain; charset=utf-8")
            .body(body)
            .send()
            .await
            .map_err(|e| RecordingError::Transport(e.to_string()))?;

        let status = response.status();
        if !status.is_success() {
            return Err(RecordingError::Transport(format!(
                "InfluxDB write returned HTTP {}",
                status.as_u16()
            )));
        }
        Ok(())
    }
}

/// Percent-encode a URL query component per RFC 3986 — everything except the
/// unreserved set `A-Z a-z 0-9 - _ . ~` is escaped as `%XX`.
fn encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            // Index a 16-entry table rather than `char::from_digit`, whose
            // `Option` has no reachable `None` here (both nibbles are < 16) but
            // still has to be answered somewhere.
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0xF) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Minimal one-shot HTTP mock: accepts one connection, reads the full
    /// request (headers + `Content-Length` body, across TCP segments),
    /// replies with `status`, and returns the captured request bytes.
    async fn mock_once(status_line: &'static str) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut data: Vec<u8> = Vec::new();
            let mut chunk = [0_u8; 4096];

            // Read until the header terminator is seen.
            loop {
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                data.extend_from_slice(&chunk[..n]);
                if find_subslice(&data, b"\r\n\r\n").is_some() {
                    break;
                }
            }

            // Parse Content-Length and read the rest of the body.
            if let Some(header_end) = find_subslice(&data, b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&data[..header_end]).to_lowercase();
                let content_len = headers
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let body_start = header_end + 4;
                while data.len() < body_start + content_len {
                    let n = socket.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    data.extend_from_slice(&chunk[..n]);
                }
            }

            let response = format!("{status_line}\r\nContent-Length: 0\r\n\r\n");
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.unwrap();
            String::from_utf8_lossy(&data).into_owned()
        });
        (format!("http://{addr}"), handle)
    }

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    #[tokio::test]
    async fn write_posts_line_protocol_and_succeeds() {
        let (url, server) = mock_once("HTTP/1.1 204 No Content").await;
        let sink = InfluxSink::new(InfluxConfig::new(url, "probe", "telemetry", "secret-token"));

        let batch = vec![
            RecordPoint::new("pose")
                .tag("robot", "amr-01")
                .field("x", 1.5_f64)
                .at_ms(1_700_000_000_000),
        ];
        sink.write(&batch).await.unwrap();

        let request = server.await.unwrap();
        // Request line + query.
        assert!(request.contains("POST /api/v2/write?org=probe&bucket=telemetry&precision=ms"));
        // Auth header — `http`/hyper lowercases header names on the wire, so
        // match case-insensitively on the name (value preserved verbatim).
        assert!(
            request
                .to_lowercase()
                .contains("authorization: token secret-token")
        );
        // Line-protocol body (case-sensitive — payload is verbatim).
        assert!(request.contains("pose,robot=amr-01 x=1.5 1700000000000"));
    }

    #[tokio::test]
    async fn write_skips_malformed_point_and_sends_the_rest() {
        let (url, server) = mock_once("HTTP/1.1 204 No Content").await;
        let sink = InfluxSink::new(InfluxConfig::new(url, "probe", "telemetry", "t"));

        // One bad point (non-finite float) + one good point. The bad one must
        // be skipped, not poison the whole batch.
        let batch = vec![
            RecordPoint::new("bad").field("x", f64::NAN),
            RecordPoint::new("good").field("y", 2.0_f64).at_ms(42),
        ];
        sink.write(&batch).await.unwrap();

        let request = server.await.unwrap();
        assert!(request.contains("good y=2 42"), "valid point must be sent");
        assert!(!request.contains("bad"), "malformed point must be dropped");
    }

    #[tokio::test]
    async fn write_all_malformed_sends_no_request() {
        // Unroutable URL — if write attempted HTTP it would fail; instead the
        // all-skipped batch must short-circuit to Ok without contacting the net.
        let sink = InfluxSink::new(InfluxConfig::new(
            "http://127.0.0.1:1",
            "probe",
            "telemetry",
            "t",
        ));
        let batch = vec![RecordPoint::new("m").field("x", f64::INFINITY)];
        sink.write(&batch).await.unwrap();
    }

    #[test]
    fn query_components_are_percent_encoded() {
        let sink = InfluxSink::new(InfluxConfig::new("http://h:8086", "my org", "a&b", "t"));
        // org space → %20, bucket '&' → %26 — no raw reserved chars leak into
        // the query string.
        assert!(sink.write_url.contains("org=my%20org"));
        assert!(sink.write_url.contains("bucket=a%26b"));
        assert!(!sink.write_url.contains("org=my org"));
    }

    #[test]
    fn encode_query_passes_unreserved_and_escapes_rest() {
        assert_eq!(encode_query("Abc-1_2.3~"), "Abc-1_2.3~");
        assert_eq!(encode_query("a b&c=d#e"), "a%20b%26c%3Dd%23e");
    }

    #[tokio::test]
    async fn write_maps_non_2xx_to_transport_error() {
        let (url, server) = mock_once("HTTP/1.1 400 Bad Request").await;
        let sink = InfluxSink::new(InfluxConfig::new(url, "probe", "telemetry", "t"));
        let batch = vec![RecordPoint::new("m").field("x", 1.0_f64)];
        let err = sink.write(&batch).await.unwrap_err();
        assert!(matches!(err, RecordingError::Transport(_)));
        assert!(format!("{err}").contains("400"));
        let _ = server.await;
    }

    #[tokio::test]
    async fn write_empty_batch_is_noop_without_request() {
        // No server — an empty batch must not attempt any HTTP at all.
        let sink = InfluxSink::new(InfluxConfig::new(
            "http://127.0.0.1:1", // unroutable; would fail if contacted
            "probe",
            "telemetry",
            "t",
        ));
        sink.write(&[]).await.unwrap();
    }

    #[tokio::test]
    async fn write_maps_connection_failure_to_transport_error() {
        // Nothing is listening on this port.
        let sink = InfluxSink::new(InfluxConfig::new(
            "http://127.0.0.1:9",
            "probe",
            "telemetry",
            "t",
        ));
        let batch = vec![RecordPoint::new("m").field("x", 1.0_f64)];
        // Bound the attempt so a stalled connect can't hang the test.
        let result = tokio::time::timeout(Duration::from_secs(5), sink.write(&batch)).await;
        let inner = result.expect("write should resolve, not hang");
        assert!(matches!(inner, Err(RecordingError::Transport(_))));
    }
}
