//! Reports once at startup how long the certificates have left.
//!
//! Site networks may have no internet, so ACME-style renewal is not available and
//! rotation is manual; this warning is the only defence. An expired certificate
//! does not degrade gracefully: handshakes are refused and the console does not
//! load at all.
//!
//! Expiry never blocks startup. Clients already refuse the handshake, and site
//! networks may lack NTP: with a wrong clock a valid certificate would keep the
//! server down.

use std::time::{SystemTime, UNIX_EPOCH};

/// Days before expiry at which the warning starts: one month of a 397-day leaf.
pub const WARN_WITHIN_DAYS: i64 = 30;

const SECS_PER_DAY: i64 = 24 * 60 * 60;

/// Whole days until the first certificate in the PEM bundle (our leaf) expires.
///
/// Negative once expired; `None` when the PEM cannot be parsed.
#[must_use]
pub fn days_until_expiry(pem: &[u8]) -> Option<i64> {
    let (_, block) = x509_parser::pem::parse_x509_pem(pem).ok()?;
    let cert = block.parse_x509().ok()?;
    let expires_at = cert.validity().not_after.timestamp();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let now = i64::try_from(now.as_secs()).ok()?;
    // Round down: calling 23 hours "1 day left" would postpone today's rotation.
    Some((expires_at - now).div_euclid(SECS_PER_DAY))
}

/// Logs the remaining lifetime; `label` names the certificate (e.g. `server certificate`).
///
/// A healthy certificate logs too, so operators see the number shrink long before
/// the first warning.
pub fn log_expiry(label: &str, pem: &[u8]) {
    let Some(days) = days_until_expiry(pem) else {
        // rustls already accepted this PEM, so this is a parser gap; say so rather
        // than silently losing expiry monitoring.
        tracing::warn!("{label}: cannot read the expiry date — expiry monitoring is off for it");
        return;
    };
    if days < 0 {
        tracing::error!(
            "{label} EXPIRED {} days ago — clients will refuse the handshake; reissue with \
             `probe-cert-issue --reissue`",
            -days
        );
    } else if days <= WARN_WITHIN_DAYS {
        tracing::warn!(
            "{label} expires in {days} days — reissue with `probe-cert-issue --reissue` before it \
             does; an expired certificate takes the console down entirely"
        );
    } else {
        tracing::info!("{label} valid for {days} more days");
    }
}

#[cfg(all(test, feature = "issue"))]
mod tests {
    // `clippy.toml`'s allow-*-in-tests only reaches `#[test]` functions, not the
    // helpers they call. A panicking fixture is a failing test, so the module opts out.
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::issue::{LeafKind, new_ca, new_leaf};

    fn leaf_valid_for(days: u32) -> Vec<u8> {
        let ca = new_ca("test", 3650).expect("ca");
        let leaf = new_leaf(
            &ca.cert_pem,
            &ca.key_pem,
            LeafKind::Server,
            &["localhost".to_owned()],
            days,
        )
        .expect("leaf");
        leaf.cert_pem.into_bytes()
    }

    #[test]
    fn reads_the_remaining_days_of_a_fresh_leaf() {
        let days = days_until_expiry(&leaf_valid_for(397)).expect("parsed");
        // Issued just now, so within one day.
        assert!((396..=397).contains(&days), "got {days}");
    }

    #[test]
    fn a_leaf_near_its_end_lands_inside_the_warning_window() {
        let days = days_until_expiry(&leaf_valid_for(7)).expect("parsed");
        assert!(days <= WARN_WITHIN_DAYS, "got {days}");
    }

    /// Control case: without it an "always warn" implementation would pass the test above.
    #[test]
    fn a_fresh_leaf_stays_outside_the_warning_window() {
        let days = days_until_expiry(&leaf_valid_for(397)).expect("parsed");
        assert!(days > WARN_WITHIN_DAYS, "got {days}");
    }

    #[test]
    fn unreadable_material_reports_unknown_rather_than_a_wrong_number() {
        assert_eq!(days_until_expiry(b"not a certificate"), None);
    }
}
