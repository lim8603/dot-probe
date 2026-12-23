//! Answering with an [`ErrorBody`].

use axum::Json;
use axum::body::to_bytes;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::ErrorBody;

/// The most of a framework's own sentence carried over into the body.
const SENTENCE_LIMIT: usize = 16 * 1024;

/// `body` answered under `status`.
#[must_use]
pub fn response(status: StatusCode, body: ErrorBody) -> Response {
    (status, Json(body)).into_response()
}

/// Puts an error that left a router as something other than JSON into the error
/// body, keeping its status and headers. A handler answers with [`response`];
/// this is for what the framework answers before or instead of one: a path, query
/// or upgrade it refuses, a route or method that is not served. Layer it over a
/// whole router with [`axum::middleware::map_response`].
pub async fn json_errors(answer: Response) -> Response {
    let status = answer.status();
    let json = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"application/json"));
    if json || !(status.is_client_error() || status.is_server_error()) {
        return answer;
    }
    let (mut parts, body) = answer.into_parts();
    let text = to_bytes(body, SENTENCE_LIMIT)
        .await
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
        .unwrap_or_default();
    let sentence = if text.is_empty() {
        status.canonical_reason().unwrap_or("refused").to_owned()
    } else {
        text
    };
    parts.headers.remove(header::CONTENT_TYPE);
    parts.headers.remove(header::CONTENT_LENGTH);
    let mut out = response(status, ErrorBody::new(sentence));
    out.headers_mut().extend(parts.headers);
    out
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    async fn read(answer: Response) -> String {
        let bytes = to_bytes(answer.into_body(), usize::MAX)
            .await
            .expect("body");
        String::from_utf8(bytes.to_vec()).expect("utf-8")
    }

    #[tokio::test]
    async fn a_plain_error_is_wrapped_and_keeps_its_status_and_headers() {
        let mut plain = (StatusCode::RANGE_NOT_SATISFIABLE, "past the end").into_response();
        plain
            .headers_mut()
            .insert(header::CONTENT_RANGE, HeaderValue::from_static("bytes */4"));
        let wrapped = json_errors(plain).await;
        assert_eq!(wrapped.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(wrapped.headers()[header::CONTENT_RANGE], "bytes */4");
        assert_eq!(wrapped.headers()[header::CONTENT_TYPE], "application/json");
        assert_eq!(read(wrapped).await, r#"{"error":"past the end"}"#);

        let empty = json_errors(StatusCode::NOT_FOUND.into_response()).await;
        assert_eq!(read(empty).await, r#"{"error":"Not Found"}"#);
    }

    #[tokio::test]
    async fn json_errors_and_successes_pass_untouched() {
        let coded = response(StatusCode::CONFLICT, ErrorBody::coded("held", "held"));
        assert_eq!(
            read(json_errors(coded).await).await,
            r#"{"error":"held","reason_code":"held"}"#
        );
        let success = (StatusCode::ACCEPTED, "queued").into_response();
        assert_eq!(read(json_errors(success).await).await, "queued");
    }
}
