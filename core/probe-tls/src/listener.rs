//! `axum::serve` 에 그대로 끼우는 TLS 리스너.
//!
//! `axum::serve(listener, app)` 를 유지하는 이유가 있다 — graceful shutdown 과
//! `into_make_service_with_connect_info::<SocketAddr>()`(감사 로그의 클라이언트 IP,
//! #101 B3)가 거기 붙어 있다. 서브 루프를 새로 짜면 그 둘을 다시 구현하게 된다.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

/// 핸드셰이크가 이 시간을 넘기면 버린다. 느린(또는 악의적인) 상대가 소켓을
/// 붙잡고 있어도 수용 슬롯이 마르지 않게 한다.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// 핸드셰이크를 마친 연결의 대기열 깊이.
const READY_BACKLOG: usize = 128;

/// TLS 를 종단하는 [`axum::serve::Listener`].
///
/// **핸드셰이크는 수용 루프 밖에서 병렬로 돈다.** 직렬로 하면 한 상대의 느린
/// 핸드셰이크가 뒤의 모든 연결을 막는다 — 인증서를 붙였는데 가용성을 잃는 셈이다.
pub struct TlsListener {
    local_addr: SocketAddr,
    ready: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
}

impl TlsListener {
    /// 주소를 잡고 수용 루프를 띄운다.
    ///
    /// # Errors
    /// 바인딩에 실패하거나 로컬 주소를 알 수 없는 경우.
    pub async fn bind(
        addr: SocketAddr,
        config: Arc<rustls::ServerConfig>,
    ) -> std::io::Result<Self> {
        Self::from_listener(TcpListener::bind(addr).await?, config)
    }

    /// 이미 잡아 둔 리스너를 감싼다(테스트가 포트 0 을 쓸 때).
    ///
    /// # Errors
    /// 로컬 주소를 알 수 없는 경우.
    pub fn from_listener(
        tcp: TcpListener,
        config: Arc<rustls::ServerConfig>,
    ) -> std::io::Result<Self> {
        let local_addr = tcp.local_addr()?;
        let (tx, ready) = mpsc::channel(READY_BACKLOG);
        let acceptor = TlsAcceptor::from(config);

        tokio::spawn(async move {
            loop {
                let (stream, peer) = tokio::select! {
                    // 리스너가 버려지면 수용을 멈춘다. 이게 없으면 태스크가
                    // 프로세스 수명 내내 남는다.
                    () = tx.closed() => break,
                    accepted = tcp.accept() => match accepted {
                        Ok(v) => v,
                        Err(e) => {
                            // 연결 하나가 죽은 것과 리스너가 죽은 것을 구분한다.
                            // 후자에서 바쁜 루프를 돌면 CPU 를 태운다.
                            tracing::debug!(error = %e, "TCP accept failed");
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            continue;
                        }
                    },
                };

                let acceptor = acceptor.clone();
                let tx = tx.clone();
                tokio::spawn(async move {
                    match tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await {
                        Ok(Ok(tls)) => {
                            // 대기열이 가득 차면 여기서 기다린다 — 떨어뜨리는 것보다
                            // 미는 편이 낫다(상대는 이미 핸드셰이크를 마쳤다).
                            let _ = tx.send((tls, peer)).await;
                        }
                        // 핸드셰이크 실패는 정상 운영에서도 늘 일어난다(포트 스캔,
                        // 잘못된 CA, mTLS 인증서 부재). error 로 올리면 로그가 잡음이 된다.
                        Ok(Err(e)) => tracing::debug!(%peer, error = %e, "TLS handshake failed"),
                        Err(_) => tracing::debug!(%peer, "TLS handshake timed out"),
                    }
                });
            }
        });

        Ok(Self { local_addr, ready })
    }
}

impl axum::serve::Listener for TlsListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        if let Some(conn) = self.ready.recv().await {
            return conn;
        }
        // 수용 태스크가 사라졌다. 트레이트가 오류를 돌려줄 자리를 주지 않으므로
        // (그리고 여기서 반환하면 axum 이 바쁜 루프를 돈다) 소리를 내고 멈춘다.
        tracing::error!("TLS accept loop ended — no further connections will be served");
        std::future::pending().await
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local_addr)
    }
}

/// 연결 상대의 주소. `ConnectInfo<PeerAddr>` 로 추출한다.
///
/// **왜 `SocketAddr` 을 그대로 쓰지 않는가.** axum 이 `SocketAddr` 에 대해
/// 맺어 주는 연결은 `TcpListener` 전용이라 TLS 리스너 위에서는 성립하지 않고,
/// 고아 규칙 때문에 우리가 `SocketAddr` 에 대신 붙여 줄 수도 없다(E0117 —
/// 트레이트도 타입도 남의 것이다). 그래서 우리 타입을 하나 세우고 **두 리스너
/// 모두에 대해** 구현한다. 평문이든 TLS든 추출부가 같은 것을 읽으므로,
/// TLS 를 켜는 순간 감사 로그의 클라이언트 IP(#101 B3)가 조용히 사라지는 일이 없다 —
/// 기계류 규정이 요구하는 개입 기록이 정확히 그 필드에 기댄다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerAddr(pub SocketAddr);

impl std::fmt::Display for PeerAddr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, TlsListener>>
    for PeerAddr
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, TlsListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, TcpListener>>
    for PeerAddr
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, TcpListener>) -> Self {
        Self(*stream.remote_addr())
    }
}
