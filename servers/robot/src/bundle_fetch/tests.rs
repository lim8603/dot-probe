//! Fetches over real mutual TLS from a listener in the test process that answers
//! as each test needs: a dropped link, a range resumed or refused, the whole
//! bundle sent again, a bundle longer than named, a status.

use std::sync::{Arc, Mutex};

use probe_tls::issue::{LeafKind, new_ca, new_leaf, new_robot_leaf};
use probe_tls::{ClientTlsMaterial, ServerTlsMaterial};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use super::*;

const BUNDLE: &[u8] = b"{\"format\":\"probe.layout.v1\",\"map\":\"m1\",\"nodes\":[]}";
const ROBOT: &str = "1b4e28ba-2fa1-11d2-883f-0016d3cca427";
const PATH: &str = "/files/v1/layout/5e1f";

/// How the listener answers one connection: the `Range` start the robot asked
/// for, if any, and how many connections came before.
type Answer = dyn Fn(Option<usize>, usize) -> Vec<u8> + Send + Sync;

struct Fleet {
    url: String,
    tls: Arc<ClientConfig>,
    /// The `Range` start of every request, in order.
    ranges: Arc<Mutex<Vec<Option<usize>>>>,
}

/// A listener that takes only a client certificate of the site's CA and answers
/// every request with what `answer` writes, then closes the connection.
async fn fleet(answer: Box<Answer>) -> Fleet {
    let ca = new_ca("site", 30).unwrap();
    let server = new_leaf(
        &ca.cert_pem,
        &ca.key_pem,
        LeafKind::Server,
        &["127.0.0.1".to_owned()],
        7,
    )
    .unwrap();
    let robot = new_robot_leaf(&ca.cert_pem, &ca.key_pem, ROBOT, 7).unwrap();
    let acceptor = TlsAcceptor::from(
        probe_tls::rustls_server_config(&ServerTlsMaterial {
            cert_pem: server.cert_pem.into_bytes(),
            key_pem: server.key_pem.into_bytes(),
            client_ca_pem: Some(ca.cert_pem.clone().into_bytes()),
        })
        .unwrap(),
    );
    let tls = probe_tls::rustls_client_config(&ClientTlsMaterial {
        ca_pem: ca.cert_pem.into_bytes(),
        identity: Some((robot.cert_pem.into_bytes(), robot.key_pem.into_bytes())),
    })
    .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&ranges);
    tokio::spawn(async move {
        let mut answered = 0;
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let Ok(mut stream) = acceptor.accept(tcp).await else {
                continue;
            };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).await.unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
            let from = head
                .lines()
                .find_map(|l| l.strip_prefix("range: bytes="))
                .and_then(|r| r.trim_end_matches('-').parse().ok());
            seen.lock().unwrap().push(from);
            let _ = stream.write_all(&answer(from, answered)).await;
            let _ = stream.shutdown().await;
            answered += 1;
        }
    });
    Fleet {
        url: format!("https://127.0.0.1:{port}{PATH}"),
        tls,
        ranges,
    }
}

fn response(status: &str, headers: &str, body: &[u8], length: usize) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {length}\r\nconnection: close\r\n{headers}\r\n"
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

/// What the fleet's listener sends: the bundle, or its tail after `from`.
fn served(from: Option<usize>) -> Vec<u8> {
    match from {
        Some(from) if from >= BUNDLE.len() => response("416 Range Not Satisfiable", "", b"", 0),
        Some(from) => {
            let range = format!(
                "content-range: bytes {from}-{}/{}\r\n",
                BUNDLE.len() - 1,
                BUNDLE.len()
            );
            let tail = &BUNDLE[from..];
            response("206 Partial Content", &range, tail, tail.len())
        }
        None => response("200 OK", "", BUNDLE, BUNDLE.len()),
    }
}

fn size() -> u64 {
    BUNDLE.len() as u64
}

#[tokio::test]
async fn a_bundle_cut_off_on_the_way_is_resumed_after_the_bytes_that_arrived() {
    let fleet = fleet(Box::new(|from, before| {
        if before == 0 {
            // The whole length promised, ten bytes sent, the link gone.
            response("200 OK", "", &BUNDLE[..10], BUNDLE.len())
        } else {
            served(from)
        }
    }))
    .await;
    let mut bytes = Vec::new();
    let cut = fetch(Some(&fleet.tls), &fleet.url, size(), &mut bytes).await;
    assert!(matches!(cut, Err(FetchError::Transfer(_))), "{cut:?}");
    assert_eq!(bytes, &BUNDLE[..10], "kept to resume from");

    fetch(Some(&fleet.tls), &fleet.url, size(), &mut bytes)
        .await
        .unwrap();
    assert_eq!(bytes, BUNDLE);
    assert_eq!(*fleet.ranges.lock().unwrap(), [None, Some(10)]);
}

#[tokio::test]
async fn a_fleet_that_sends_the_whole_bundle_again_is_read_from_the_start() {
    let fleet = fleet(Box::new(|_, _| served(None))).await;
    let mut bytes = BUNDLE[..10].to_vec();
    fetch(Some(&fleet.tls), &fleet.url, size(), &mut bytes)
        .await
        .unwrap();
    assert_eq!(bytes, BUNDLE);
    assert_eq!(*fleet.ranges.lock().unwrap(), [Some(10)]);
}

#[tokio::test]
async fn bytes_that_cannot_be_resumed_are_let_go() {
    let fleet = fleet(Box::new(|from, before| match before {
        0 => served(from.map(|_| BUNDLE.len())),
        1 => {
            let range = format!("content-range: bytes 0-9/{}\r\n", BUNDLE.len());
            response("206 Partial Content", &range, &BUNDLE[..10], 10)
        }
        _ => response("200 OK", "", BUNDLE, BUNDLE.len()),
    }))
    .await;
    let mut bytes = BUNDLE[..10].to_vec();
    let refused = fetch(Some(&fleet.tls), &fleet.url, size(), &mut bytes).await;
    assert!(
        matches!(
            refused,
            Err(FetchError::Status(StatusCode::RANGE_NOT_SATISFIABLE))
        ),
        "{refused:?}"
    );
    assert!(bytes.is_empty());

    let mut bytes = BUNDLE[..10].to_vec();
    let elsewhere = fetch(Some(&fleet.tls), &fleet.url, size(), &mut bytes).await;
    assert!(
        matches!(elsewhere, Err(FetchError::Transfer(_))),
        "{elsewhere:?}"
    );
    assert!(bytes.is_empty(), "a range from another byte");

    let mut bytes = Vec::new();
    let long = fetch(Some(&fleet.tls), &fleet.url, size() - 1, &mut bytes).await;
    assert!(matches!(long, Err(FetchError::TooLong(_))), "{long:?}");
    assert!(bytes.is_empty());
}

#[tokio::test]
async fn a_status_stops_the_fetch_and_keeps_the_bytes_for_the_next_try() {
    let fleet = fleet(Box::new(|_, before| {
        let status = ["404 Not Found", "403 Forbidden"][before % 2];
        response(status, "", b"", 0)
    }))
    .await;
    let mut bytes = BUNDLE[..10].to_vec();
    for status in [StatusCode::NOT_FOUND, StatusCode::FORBIDDEN] {
        let answer = fetch(Some(&fleet.tls), &fleet.url, size(), &mut bytes).await;
        assert!(
            matches!(answer, Err(FetchError::Status(s)) if s == status),
            "{answer:?}"
        );
        assert_eq!(bytes, &BUNDLE[..10]);
    }
}

#[tokio::test]
async fn a_url_is_fetched_only_over_the_robots_own_transport() {
    let fleet = fleet(Box::new(|from, _| served(from))).await;
    let mut bytes = Vec::new();
    for (tls, url) in [
        (None, fleet.url.as_str()),
        (Some(&fleet.tls), "http://127.0.0.1:1/files/v1/layout/5e1f"),
        (Some(&fleet.tls), "ftp://127.0.0.1/files"),
        (Some(&fleet.tls), "not a url"),
    ] {
        let refused = fetch(tls, url, size(), &mut bytes).await;
        assert!(
            matches!(refused, Err(FetchError::Url { .. })),
            "{url}: {refused:?}"
        );
    }
    assert!(fleet.ranges.lock().unwrap().is_empty(), "nothing dialled");
}

#[tokio::test]
async fn a_listener_that_is_down_fails_the_fetch_at_once_as_refused() {
    // The near end of a held connection: nobody listens there, and no test beside this
    // one is given it. A socket only bound would not do: macOS drops the SYN to one.
    let far = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let near = std::net::TcpStream::connect(far.local_addr().unwrap()).unwrap();
    let port = near.local_addr().unwrap().port();
    let started = std::time::Instant::now();
    let mut bytes = b"kept".to_vec();
    let err = fetch(
        None,
        &format!("http://127.0.0.1:{port}{PATH}"),
        64,
        &mut bytes,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(&err, FetchError::Connect(why) if why.starts_with("refused")),
        "{err}"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(bytes, b"kept", "kept to resume from");
}
