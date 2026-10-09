//! A TLS listener that plugs straight into `axum::serve`.
//!
//! Keeping `axum::serve(listener, app)` preserves graceful shutdown and connect info
//! (the client IP in the audit log); a hand-written serve loop would have to
//! reimplement both.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

/// Handshakes longer than this are dropped so slow or hostile peers cannot hold sockets.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Queue depth for connections that finished the handshake.
const READY_BACKLOG: usize = 128;

/// An [`axum::serve::Listener`] that terminates TLS.
///
/// Handshakes run concurrently outside the accept loop; done serially, one slow
/// peer would block every connection behind it.
pub struct TlsListener {
    local_addr: SocketAddr,
    ready: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
}

impl TlsListener {
    /// Binds `addr` and starts the accept loop.
    ///
    /// # Errors
    /// Binding fails or the local address cannot be read.
    pub async fn bind(
        addr: SocketAddr,
        config: Arc<rustls::ServerConfig>,
    ) -> std::io::Result<Self> {
        Self::from_listener(TcpListener::bind(addr).await?, config)
    }

    /// Wraps an already bound listener (tests bind port 0).
    ///
    /// # Errors
    /// The local address cannot be read.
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
                    // Stop once the listener is dropped, or the task outlives it.
                    () = tx.closed() => break,
                    accepted = tcp.accept() => match accepted {
                        Ok(v) => v,
                        Err(e) => {
                            // Back off so a broken listener does not spin the CPU.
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
                            // Wait when the queue is full rather than drop a peer
                            // that already completed the handshake.
                            let _ = tx.send((tls, peer)).await;
                        }
                        // Handshake failures are routine (port scans, wrong CA, missing
                        // client certificate); logging them as errors would be noise.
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
        // The accept task is gone. The trait has no error path and returning would
        // make axum spin, so log loudly and park.
        tracing::error!("TLS accept loop ended — no further connections will be served");
        std::future::pending().await
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local_addr)
    }
}

/// The peer address, extracted as `ConnectInfo<PeerAddr>`.
///
/// axum only implements `Connected` for `SocketAddr` on `TcpListener`, and the orphan
/// rule (E0117) forbids adding it for our listener. This newtype implements it for
/// both listeners, so the audit log keeps the client IP whether or not TLS is on;
/// machinery regulations rely on that field for intervention records.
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

/// The peer address and the certificate the peer presented, extracted as
/// `ConnectInfo<TlsPeer>`.
///
/// A handler that tells callers apart by certificate reads it here: the handshake
/// only proves the certificate chains to our CA, and every site service shares that
/// CA. Over plaintext there is no certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsPeer {
    pub addr: SocketAddr,
    /// The peer's end-entity certificate, DER.
    pub certificate: Option<Vec<u8>>,
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, TlsListener>>
    for TlsPeer
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, TlsListener>) -> Self {
        let certificate = stream
            .io()
            .get_ref()
            .1
            .peer_certificates()
            .and_then(<[_]>::first)
            .map(|c| c.as_ref().to_vec());
        Self {
            addr: *stream.remote_addr(),
            certificate,
        }
    }
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, TcpListener>>
    for TlsPeer
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, TcpListener>) -> Self {
        Self {
            addr: *stream.remote_addr(),
            certificate: None,
        }
    }
}
