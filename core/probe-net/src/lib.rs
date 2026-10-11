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
//!   [`DialError::NoAnswer`].
//!
//! Setting `PROBE_DIAL_OS_DEFAULT=1` hands the decision back to the OS (one
//! attempt for the whole deadline), only to tell on a site whether this rule is
//! what changed a behaviour. See ADR-092.

use std::io;
use std::net::SocketAddr;
use std::sync::OnceLock;
use std::time::Duration;

use tokio::net::{TcpSocket, TcpStream};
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
    let addresses: Vec<SocketAddr> = match tokio::net::lookup_host(target).await {
        Ok(found) => found.collect(),
        Err(e) => {
            return Err(DialError::Unresolved {
                target: target.to_owned(),
                reason: e.to_string(),
            });
        }
    };
    if addresses.is_empty() {
        return Err(DialError::Unresolved {
            target: target.to_owned(),
            reason: "no address".to_owned(),
        });
    }
    if os_default() {
        return dial_os_default(target, &addresses, deadline).await;
    }

    let end = Instant::now() + deadline;
    let mut attempts = 0;
    let mut last = String::new();
    loop {
        let mut refused = 0;
        for &address in &addresses {
            let now = Instant::now();
            if now >= end {
                break;
            }
            let slot = now + ATTEMPT;
            attempts += 1;
            match attempt(address, (end - now).min(ATTEMPT)).await {
                Ok(stream) => return Ok(stream),
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => refused += 1,
                Err(e) => {
                    last = format!("{address}: {e}");
                    // A fast failure (an unreachable network) waits out its slot,
                    // so the spacing of attempts stays one second whatever failed.
                    tokio::time::sleep_until(slot.min(end)).await;
                }
            }
        }
        if refused == addresses.len() {
            return Err(DialError::Refused {
                target: target.to_owned(),
            });
        }
        if Instant::now() >= end {
            return Err(DialError::NoAnswer {
                target: target.to_owned(),
                deadline,
                attempts,
                last,
            });
        }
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

/// The OS's own behaviour: one connect per address for the whole deadline.
async fn dial_os_default(
    target: &str,
    addresses: &[SocketAddr],
    deadline: Duration,
) -> Result<TcpStream, DialError> {
    let connect = TcpStream::connect(addresses);
    match tokio::time::timeout(deadline, connect).await {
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

    /// The control for the refusal test in `tests/dial.rs`: left to the OS,
    /// Windows takes about two seconds to report a refusal and Linux none, so
    /// the fast refusal there is this crate's doing.
    #[tokio::test]
    async fn left_to_the_os_a_refusal_takes_what_the_os_takes() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let address: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let started = std::time::Instant::now();
        let outcome = dial_os_default("test", &[address], Duration::from_secs(5)).await;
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
}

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
