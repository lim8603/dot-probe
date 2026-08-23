//! 인증서가 언제 죽는지 기동 때 한 번 말한다 (이월 B31 ⓐ).
//!
//! 현장망에는 인터넷이 없을 수 있어 ACME 류 자동 갱신이 성립하지 않는다. 회전은
//! 사람이 하고, 그러면 **알림이 유일한 방어선**이다. 그리고 만료된 인증서는
//! 조용히 실패하지 않는다 — 핸드셰이크가 통째로 거절되므로 **관제 화면이 아예
//! 뜨지 않는다.**
//!
//! 만료를 발견해도 **기동을 막지는 않는다**(#130 Master 결정). 거절은 이미
//! 클라이언트 쪽 핸드셰이크에 있어 서버가 한 번 더 거절해도 얻는 것이 없고,
//! 반대로 현장망은 NTP 가 없을 수 있어 **시계가 틀리면 멀쩡한 인증서로도 서버가
//! 안 뜨는** 실패 모드가 생긴다.

use std::time::{SystemTime, UNIX_EPOCH};

/// 이 안에 들면 경고한다. 잎사귀 기본 수명 397일 기준 한 달 여유 (#130 Master 결정).
pub const WARN_WITHIN_DAYS: i64 = 30;

const SECS_PER_DAY: i64 = 24 * 60 * 60;

/// PEM 묶음의 **첫 인증서**(우리가 제시하는 잎사귀) 만료까지 남은 일수.
/// 이미 지났으면 음수. 읽을 수 없으면 `None`.
#[must_use]
pub fn days_until_expiry(pem: &[u8]) -> Option<i64> {
    let (_, block) = x509_parser::pem::parse_x509_pem(pem).ok()?;
    let cert = block.parse_x509().ok()?;
    let expires_at = cert.validity().not_after.timestamp();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let now = i64::try_from(now.as_secs()).ok()?;
    // 남은 일수는 **내림**이다 — 23시간 남은 인증서를 "1일 남음"이라 말하면
    // 오늘 회전해야 하는 것을 내일 일로 읽게 된다.
    Some((expires_at - now).div_euclid(SECS_PER_DAY))
}

/// 남은 수명을 로그로 남긴다. `label` 은 어느 인증서인지(`server certificate` 등).
///
/// 정상도 한 줄 남긴다 — 남은 일수를 **평소에 보아 둔 사람만** 그 숫자가 줄어드는
/// 것을 알아챈다. 경고가 처음 뜨는 날 그것이 무슨 뜻인지 배우게 하지 않는다.
pub fn log_expiry(label: &str, pem: &[u8]) {
    let Some(days) = days_until_expiry(pem) else {
        // rustls 가 이미 받아들인 PEM 이므로 여기서 실패하면 우리 파서 쪽 문제다.
        // 조용히 넘기면 만료 감시가 **꺼진 줄도 모르고 꺼진다**.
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
    // helpers they call. Fixture setup panicking *is* the test failing, so the
    // whole module opts out (RSK-014 (3) / TASK-140).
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
        // 발급이 방금 났으므로 하루 오차 안에 들어야 한다.
        assert!((396..=397).contains(&days), "got {days}");
    }

    #[test]
    fn a_leaf_near_its_end_lands_inside_the_warning_window() {
        let days = days_until_expiry(&leaf_valid_for(7)).expect("parsed");
        assert!(days <= WARN_WITHIN_DAYS, "got {days}");
    }

    /// 양성 대조 — 창 **밖**의 인증서는 경고를 켜지 않아야 한다. 이것이 없으면
    /// "항상 경고" 구현도 위 테스트를 통과한다.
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
