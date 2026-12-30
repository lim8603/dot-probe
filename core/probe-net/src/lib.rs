//! Outbound TCP connects whose failure means the same thing on every OS.
//!
//! The OS decides by default how long a failing connect takes, and the two we
//! ship on disagree: Windows answers a refusal only after about two seconds,
//! because it re-sends the SYN after the RST, while Linux answers at once; and
//! each keeps its own retransmission table for a peer that stays silent. The
//! same outage then looks different on a Windows site server and a Linux robot.
//!
//! [`dial`] takes that decision away from the OS:
//!
//! - one attempt is one SYN given [`ATTEMPT`] (the initial retransmission
//!   timeout of RFC 6298), with the OS's own SYN retransmissions turned off;
//! - a refusal from every address fails at once as [`DialError::Refused`]: no
//!   process listens there, and asking again cannot change that;
//! - anything else (silence, an unreachable network) is tried again in the next
//!   one-second slot until the caller's deadline, then fails as
//!   [`DialError::NoAnswer`];
//! - a name with several addresses tries all of them in every slot, at once, so
//!   one silent address cannot spend the time a reachable one needs;
//! - the deadline runs from the call, the name lookup included.
//!
//! Setting `PROBE_DIAL_OS_DEFAULT=1` hands the decision back to the OS (one
//! attempt for the whole deadline), only to tell on a site whether this rule is
//! what changed a behaviour. See ADR-092.

use std::io;
use std::net::SocketAddr;
use std::sync::OnceLock;
use std::time::Duration;

use tokio::net::{TcpSocket, TcpStream};
use tokio::task::JoinSet;
use tokio::time::Instant;

/// How long one attempt waits for an answer, and the spacing of attempts.
pub const ATTEMPT: Duration = Duration::from_secs(1);

/// The environment variable that returns connect failures to the OS defaults.
pub const OS_DEFAULT_VAR: &str = "PROBE_DIAL_OS_DEFAULT";

/// Why a connect failed. The `Display` text starts with the reason word
/// (`refused`, `no_answer`, `unresolved`) so logs read the same on every OS.
#[derive(Debug, thiserror::Error)]
pub enum DialError {
    /// Every address refused: the host is up and nothing listens on the port.
    #[error("refused: nothing listens at {target}")]
    Refused { target: String },
    /// No address took the connection before the deadline: the host, the
    /// network or a firewall in between is silent or unreachable.
    #[error(
        "no_answer: {target} did not take the connection within {deadline:?} ({attempts} attempts; last: {last})"
    )]
    NoAnswer {
        target: String,
        deadline: Duration,
        attempts: u32,
        last: String,
    },
    /// The name does not resolve, or resolves to nothing.
    #[error("unresolved: {target}: {reason}")]
    Unresolved { target: String, reason: String },
}

impl DialError {
    /// Whether the peer's host answered that nothing listens there.
    #[must_use]
    pub fn is_refused(&self) -> bool {
        matches!(self, Self::Refused { .. })
    }
}

/// Connects to `target` (`host:port`) by the rule in the crate documentation,
/// giving up at `deadline` from now.
///
/// # Errors
///
/// [`DialError::Refused`] as soon as every address refuses,
/// [`DialError::NoAnswer`] at the deadline, [`DialError::Unresolved`] when the
/// name has no address.
pub async fn dial(target: &str, deadline: Duration) -> Result<TcpStream, DialError> {
    if os_default() {
        let end = Instant::now() + deadline;
        let addresses = resolve(target, deadline, end, tokio::net::lookup_host(target)).await?;
        return dial_os_default(target, &addresses, deadline, end).await;
    }
    dial_with(target, deadline, tokio::net::lookup_host(target), attempt).await
}

/// [`dial`] by its own rule with the name lookup and the single attempt given, so
/// a test can stand in a slow resolver and peers that refuse, stay silent or
/// come up late.
async fn dial_with<A, S, F>(
    target: &str,
    deadline: Duration,
    lookup: impl Future<Output = io::Result<A>>,
    connect: impl Fn(SocketAddr, Duration) -> F,
) -> Result<S, DialError>
where
    A: Iterator<Item = SocketAddr>,
    F: Future<Output = io::Result<S>> + Send + 'static,
    S: Send + 'static,
{
    let end = Instant::now() + deadline;
    let addresses = resolve(target, deadline, end, lookup).await?;
    dial_addresses(target, &addresses, deadline, end, connect).await
}

/// The addresses `lookup` gives for `target`, by `end`.
async fn resolve<A>(
    target: &str,
    deadline: Duration,
    end: Instant,
    lookup: impl Future<Output = io::Result<A>>,
) -> Result<Vec<SocketAddr>, DialError>
where
    A: Iterator<Item = SocketAddr>,
{
    let unresolved = |reason: String| DialError::Unresolved {
        target: target.to_owned(),
        reason,
    };
    // A name service that does not answer is the name's failure, not the peer's,
    // so it reads as `unresolved` rather than `no_answer`.
    let addresses: Vec<SocketAddr> = match tokio::time::timeout_at(end, lookup).await {
        Ok(Ok(found)) => found.collect(),
        Ok(Err(e)) => return Err(unresolved(e.to_string())),
        Err(_) => {
            return Err(unresolved(format!(
                "the name service did not answer within {deadline:?}"
            )));
        }
    };
    if addresses.is_empty() {
        return Err(unresolved("no address".to_owned()));
    }
    Ok(addresses)
}

/// The attempt loop of [`dial`] over resolved `addresses`, giving up at `end`;
/// `connect` is one attempt at an address, given how long it may wait.
async fn dial_addresses<S, F>(
    target: &str,
    addresses: &[SocketAddr],
    deadline: Duration,
    end: Instant,
    connect: impl Fn(SocketAddr, Duration) -> F,
) -> Result<S, DialError>
where
    F: Future<Output = io::Result<S>> + Send + 'static,
    S: Send + 'static,
{
    let mut attempts: u32 = 0;
    let mut last = String::new();
    loop {
        let now = Instant::now();
        if now >= end {
            return Err(DialError::NoAnswer {
                target: target.to_owned(),
                deadline,
                attempts,
                last,
            });
        }
        let slot = now + ATTEMPT;
        let wait = (end - now).min(ATTEMPT);
        // Dropping the set on the first connection aborts the attempts still
        // waiting, which closes their sockets.
        let mut round = JoinSet::new();
        for &address in addresses {
            let tried = connect(address, wait);
            round.spawn(async move { (address, tried.await) });
            attempts = attempts.saturating_add(1);
        }
        let mut refused = 0;
        while let Some(joined) = round.join_next().await {
            match joined {
                Ok((_, Ok(stream))) => return Ok(stream),
                Ok((_, Err(e))) if e.kind() == io::ErrorKind::ConnectionRefused => refused += 1,
                Ok((address, Err(e))) => last = format!("{address}: {e}"),
                Err(e) => last = e.to_string(),
            }
        }
        if refused == addresses.len() {
            return Err(DialError::Refused {
                target: target.to_owned(),
            });
        }
        // A fast failure (an unreachable network) waits out its slot, so the
        // spacing of attempts stays one second whatever failed.
        tokio::time::sleep_until(slot.min(end)).await;
    }
}

/// One SYN to `address`, given `wait`.
async fn attempt(address: SocketAddr, wait: Duration) -> io::Result<TcpStream> {
    let socket = if address.is_ipv4() {
        TcpSocket::new_v4()?
    } else {
        TcpSocket::new_v6()?
    };
    #[cfg(target_os = "windows")]
    windows::no_syn_retransmissions(&socket)?;
    match tokio::time::timeout(wait, socket.connect(address)).await {
        Ok(result) => result,
        Err(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "no answer")),
    }
}

/// The OS's own behaviour: one connect per address, in turn, until `end`.
async fn dial_os_default(
    target: &str,
    addresses: &[SocketAddr],
    deadline: Duration,
    end: Instant,
) -> Result<TcpStream, DialError> {
    let connect = TcpStream::connect(addresses);
    match tokio::time::timeout_at(end, connect).await {
        Ok(Ok(stream)) => Ok(stream),
        Ok(Err(e)) if e.kind() == io::ErrorKind::ConnectionRefused => Err(DialError::Refused {
            target: target.to_owned(),
        }),
        Ok(Err(e)) => Err(DialError::NoAnswer {
            target: target.to_owned(),
            deadline,
            attempts: 1,
            last: e.to_string(),
        }),
        Err(_) => Err(DialError::NoAnswer {
            target: target.to_owned(),
            deadline,
            attempts: 1,
            last: "timed out".to_owned(),
        }),
    }
}

/// Whether [`OS_DEFAULT_VAR`] is set to `1`, read once per process.
fn os_default() -> bool {
    static OS_DEFAULT: OnceLock<bool> = OnceLock::new();
    *OS_DEFAULT.get_or_init(|| std::env::var(OS_DEFAULT_VAR).is_ok_and(|v| v.trim() == "1"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// A local port nobody listens on, for as long as what comes with it is held: one let go
    /// may be given to a test beside this one. It is the near end of a connection, since a
    /// SYN to a socket that is only bound is refused on Linux and Windows but dropped on macOS.
    fn closed_port() -> (impl Sized, u16) {
        let far = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let near = std::net::TcpStream::connect(far.local_addr().unwrap()).unwrap();
        let port = near.local_addr().unwrap().port();
        ((far, near), port)
    }

    /// The control for the refusal test in `tests/dial.rs`: left to the OS,
    /// Windows takes about two seconds to report a refusal and Linux none, so
    /// the fast refusal there is this crate's doing.
    #[tokio::test]
    async fn left_to_the_os_a_refusal_takes_what_the_os_takes() {
        let (_held, port) = closed_port();
        let address: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let started = std::time::Instant::now();
        let deadline = Duration::from_secs(5);
        let outcome =
            dial_os_default("test", &[address], deadline, Instant::now() + deadline).await;
        let took = started.elapsed();
        assert!(
            outcome.as_ref().is_err_and(DialError::is_refused),
            "{outcome:?}"
        );
        if cfg!(target_os = "windows") {
            assert!(took >= Duration::from_millis(1500), "took {took:?}");
        } else {
            assert!(took < Duration::from_millis(300), "took {took:?}");
        }
    }

    /// TEST-NET-1 (RFC 5737): never routed, so it stays silent or fails at once.
    const SILENT: &str = "192.0.2.1:9";

    /// A lookup that outlasts the deadline ends at the deadline, as `unresolved`.
    #[tokio::test(start_paused = true)]
    async fn a_slow_name_lookup_ends_at_the_deadline() {
        let started = Instant::now();
        let lookup = async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(vec![SILENT.parse::<SocketAddr>().unwrap()].into_iter())
        };
        let error = dial_with("slow.example:9", Duration::from_secs(3), lookup, attempt)
            .await
            .expect_err("the lookup outlasts the deadline");
        assert!(error.to_string().starts_with("unresolved:"), "{error}");
        assert_eq!(started.elapsed(), Duration::from_secs(3));
    }

    /// The time the lookup took is spent: the attempts get only what is left.
    #[tokio::test]
    async fn the_lookup_spends_the_same_deadline_as_the_attempts() {
        let started = std::time::Instant::now();
        let lookup = async {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            Ok(vec![SILENT.parse::<SocketAddr>().unwrap()].into_iter())
        };
        let error = dial_with("slow.example:9", Duration::from_secs(2), lookup, attempt)
            .await
            .expect_err("never answers");
        let took = started.elapsed();
        let DialError::NoAnswer { attempts, .. } = &error else {
            panic!("expected no_answer, got {error}");
        };
        assert_eq!(*attempts, 1, "0.8 s left is one attempt: {error}");
        assert!(took < Duration::from_millis(2300), "took {took:?}");
    }

    /// A silent address does not hide a reachable one, whichever comes first,
    /// even when the deadline is a single slot.
    #[tokio::test]
    async fn a_silent_address_does_not_hide_a_reachable_one() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let live = listener.local_addr().unwrap();
        let silent: SocketAddr = SILENT.parse().unwrap();
        for addresses in [[silent, live], [live, silent]] {
            let stream = dial_addresses(
                "two",
                &addresses,
                ATTEMPT,
                Instant::now() + ATTEMPT,
                attempt,
            )
            .await
            .expect("the reachable address connects");
            assert_eq!(stream.peer_addr().unwrap(), live);
        }
    }

    /// A refusal among silence is not a refusal of the name: the silent address
    /// may still answer, so the name fails as `no_answer` at the deadline.
    #[tokio::test]
    async fn a_refusal_and_silence_end_as_no_answer() {
        let (_held, port) = closed_port();
        let closed: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let silent: SocketAddr = SILENT.parse().unwrap();
        let deadline = Duration::from_millis(1500);
        let error = dial_addresses(
            "two",
            &[closed, silent],
            deadline,
            Instant::now() + deadline,
            attempt,
        )
        .await
        .expect_err("nothing connects");
        let DialError::NoAnswer { attempts, .. } = &error else {
            panic!("expected no_answer, got {error}");
        };
        assert_eq!(*attempts, 4, "two addresses in each of two slots: {error}");
    }
}

#[cfg(test)]
mod dial_props;

#[cfg(target_os = "windows")]
mod windows {
    use std::io;
    use std::os::windows::io::AsRawSocket;

    use windows_sys::Win32::Networking::WinSock::{
        SIO_TCP_INITIAL_RTO, TCP_INITIAL_RTO_NO_SYN_RETRANSMISSIONS, TCP_INITIAL_RTO_PARAMETERS,
        WSAGetLastError, WSAIoctl,
    };

    /// Turns off the SYN retransmissions of one socket, the refusal's included,
    /// so a connect ends after its first SYN: at once on a refusal, after the
    /// initial retransmission timeout (one second) on silence.
    #[allow(
        unsafe_code,
        reason = "WSAIoctl is the only way to set SIO_TCP_INITIAL_RTO"
    )]
    pub(super) fn no_syn_retransmissions(socket: &impl AsRawSocket) -> io::Result<()> {
        let parameters = TCP_INITIAL_RTO_PARAMETERS {
            // Zero keeps the default initial round-trip estimate.
            Rtt: 0,
            // The documented value is the USHORT -2; the field is one byte wide.
            #[allow(
                clippy::cast_possible_truncation,
                reason = "the field is a UCHAR; the low byte is the documented 0xFE"
            )]
            MaxSynRetransmissions: TCP_INITIAL_RTO_NO_SYN_RETRANSMISSIONS as u8,
        };
        let mut returned = 0u32;
        // SAFETY: the socket handle is live for the call (borrowed from its owner),
        // the input buffer is a properly sized local struct, no output buffer or
        // overlapped I/O is used, and `returned` outlives the call.
        let status = unsafe {
            WSAIoctl(
                usize::try_from(socket.as_raw_socket()).map_err(io::Error::other)?,
                SIO_TCP_INITIAL_RTO,
                std::ptr::from_ref(&parameters).cast(),
                u32::try_from(size_of::<TCP_INITIAL_RTO_PARAMETERS>()).map_err(io::Error::other)?,
                std::ptr::null_mut(),
                0,
                &raw mut returned,
                std::ptr::null_mut(),
                None,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            // SAFETY: reads the calling thread's last WinSock error; no arguments.
            Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }))
        }
    }
}
