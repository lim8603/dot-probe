//! 헬스 집약 — 두 곳에서 읽어 **한 프레임**으로 (TASK-064 슬라이스 ②-b, ADR-048).
//!
//! agent 가 보고하는 것은 관리 대상마다 하나가 아니라 **호스트마다 하나**다. 관리 대상이
//! 넷이면 프레임도 넷인 설계는 Solution 이 그것을 다시 호스트로 묶게 만들고, 그 묶음이
//! 어긋나는 순간(하나만 늦게 도착)에는 **일부만 갱신된 호스트**라는 상태가 생긴다.
//!
//! # 못 읽은 것과 0 을 가른다
//!
//! [`HostIndicators::degraded_reason`] 이 그 칸이다. 디스크가 꽉 찬 호스트와 디스크를
//! 못 읽은 호스트는 화면에서 같아 보이면 안 된다 — 하나는 조치가 필요하고 하나는
//! **관측이 고장 난 것**이다.

use probe_system::{SystemMonitorPort, SystemSnapshot};

use crate::supervise::SoftwareState;

/// 원격에서 의미가 있는 호스트 지표.
///
/// ⚠ **proto 와 1:1 이 아니다 — 총량 셋은 여기 남고 위 축으로는 안 나간다.**
/// 아래 축(`HostHealth` → 관리 대상 SW)은 이 숫자로 **자기 부하를 던다**: 비율을
/// 내려면 총량이 필요하고, 관리 대상에게는 `GetHostInfo` 를 부를 통로가 없다.
/// 위 축(Solution)은 사양을 이미 원장에 들고 있어 [`Self::host_info_revision`]
/// 한 칸이면 된다 (TASK-167 잔여 · Master #144 ④).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostIndicators {
    /// 0.0 ~ 1.0, 코어 수로 정규화됨.
    pub cpu_utilization: f64,
    /// 물리 메모리 전체. **아래 축 전용** — 위로는 안 나간다.
    pub memory_total_bytes: u64,
    /// 사용 중.
    pub memory_used_bytes: u64,
    /// 마운트 전체의 합. **아래 축 전용** — 위로는 안 나간다.
    pub disk_total_bytes: u64,
    /// 남은 것의 합.
    pub disk_free_bytes: u64,
    /// 논리 코어 수. **아래 축 전용** — 위로는 안 나간다(`cpu_utilization` 이
    /// 이미 코어 수로 정규화돼 있어 받는 쪽이 이 값을 몰라도 된다).
    pub core_count: u32,
    /// 호스트 가동 시간.
    pub host_uptime_secs: u64,
    /// 비어 있지 않으면 위 값들을 믿지 않는다.
    pub degraded_reason: String,
    /// `GetHostInfo.revision` 과 같은 값. **스냅샷이 아니라 기계의 성질**이라
    /// 샘플러가 시작할 때 한 번 읽어 매 프레임에 도장처럼 찍는다.
    ///
    /// 그래서 [`Self::degraded`] 프레임도 이 값을 들 수 있다 — 지표 관측이
    /// 고장 난 것과 기계가 무엇인지는 다른 사실이다.
    pub host_info_revision: String,
}

impl HostIndicators {
    /// 관측이 실패했다 — 값 대신 사유를 든다.
    #[must_use]
    pub fn degraded(reason: impl Into<String>) -> Self {
        Self {
            degraded_reason: reason.into(),
            ..Self::default()
        }
    }

    /// 이 프레임의 값을 믿어도 되는가.
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.degraded_reason.is_empty()
    }

    /// 정체 도장을 찍는다.
    ///
    /// 관측(`snapshot`)과 **수명이 달라** 만드는 자리도 다르다 — 지표는 매 틱
    /// 새로 읽고 이 값은 샘플러 수명에 한 번 읽는다. 그 차이가 이번 정리의
    /// 요점이라 코드에서도 갈라 둔다.
    #[must_use]
    pub fn with_host_info_revision(mut self, revision: impl Into<String>) -> Self {
        self.host_info_revision = revision.into();
        self
    }
}

/// 한 관리 대상의 관측된 상태.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedStatus {
    /// 패키지 이름.
    pub package_name: String,
    /// 깔려 있는 버전.
    pub version: String,
    /// 지금 상태.
    pub state: SoftwareState,
}

/// 호스트 하나의 한 프레임.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthFrame {
    /// 호스트 지표.
    pub host: HostIndicators,
    /// 관리 대상들.
    pub managed: Vec<ManagedStatus>,
}

/// 없으면 사유 목록에 이름을 남기고 기본값을 쓴다 — **조용히 0 을 보내지 않는다**는
/// 규칙을 세 자리에 복제하지 않으려고 묶었다.
fn or_missing<T: Default>(
    value: Option<T>,
    name: &'static str,
    missing: &mut Vec<&'static str>,
) -> T {
    value.unwrap_or_else(|| {
        missing.push(name);
        T::default()
    })
}

/// `probe-system` 스냅샷을 원격 지표로 접는다.
///
/// **디스크는 마운트별로 오는데 합쳐서 보낸다** — 어느 마운트인지는 원격 판단에 필요
/// 없고, 필요해지면 `GetStatus` 로 그 호스트를 직접 본다. 프레임이 주기적이라
/// **크기가 곧 상시 대역**이라서 나르지 않을 것은 나르지 않는다.
#[must_use]
pub fn indicators_from(snapshot: &SystemSnapshot) -> HostIndicators {
    let mut missing: Vec<&'static str> = Vec::new();

    let cpu_utilization = or_missing(
        snapshot.cpu.as_ref().map(|cpu| cpu.utilization),
        "cpu",
        &mut missing,
    );

    let (memory_total_bytes, memory_used_bytes) = or_missing(
        snapshot
            .memory
            .as_ref()
            .map(|memory| (memory.total_bytes, memory.used_bytes)),
        "memory",
        &mut missing,
    );

    // 빈 목록은 실패가 아니다 — 열거는 됐고 마운트가 없다는 뜻이다
    // (`probe-system` 이 그 둘을 `Option` 과 빈 `Vec` 으로 이미 갈라 뒀다).
    let (disk_total_bytes, disk_free_bytes) = or_missing(
        snapshot.disks.as_ref().map(|disks| {
            disks.iter().fold((0u64, 0u64), |(total, free), disk| {
                (
                    total.saturating_add(disk.total_bytes),
                    free.saturating_add(disk.available_bytes),
                )
            })
        }),
        "disks",
        &mut missing,
    );

    HostIndicators {
        cpu_utilization,
        memory_total_bytes,
        memory_used_bytes,
        disk_total_bytes,
        disk_free_bytes,
        core_count: u32::try_from(snapshot.core_count).unwrap_or(u32::MAX),
        host_uptime_secs: snapshot.uptime_seconds,
        // **부분 실패도 사유를 남긴다.** CPU 만 못 읽었는데 나머지를 유효하다고
        // 보내면, 화면은 CPU 0% 인 멀쩡한 호스트를 그린다.
        degraded_reason: if missing.is_empty() {
            String::new()
        } else {
            format!("no reading for: {}", missing.join(", "))
        },
        // 스냅샷은 정체를 모른다 — 샘플러가 [`HostIndicators::with_host_info_revision`]
        // 로 찍는다. 수명이 다른 값이라 만드는 자리도 다르다.
        host_info_revision: String::new(),
    }
}

/// 모니터에서 한 번 읽는다. **실패해도 프레임은 나간다** — 지표가 없다고 보고를
/// 멈추면 Solution 은 *"지표를 못 읽는 호스트"* 와 *"죽은 호스트"* 를 구별할 수 없다.
pub fn read_indicators<M: SystemMonitorPort>(monitor: &mut M) -> HostIndicators {
    match monitor.snapshot() {
        Ok(snapshot) => indicators_from(&snapshot),
        Err(e) => HostIndicators::degraded(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_system::stub::StubSystemMonitor;
    use probe_system::types::{CpuIndicators, DiskIndicators, MemoryIndicators};

    fn cpu(utilization: f64) -> CpuIndicators {
        CpuIndicators {
            utilization,
            pressure: 0.0,
            global_usage_raw_percent: 0.0,
        }
    }

    fn memory(total_bytes: u64, used_bytes: u64) -> MemoryIndicators {
        MemoryIndicators {
            total_bytes,
            used_bytes,
            available_bytes: total_bytes - used_bytes,
            available_ratio: 0.5,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_in_use_ratio: None,
        }
    }

    fn disk(mount: &str, total_bytes: u64, available_bytes: u64) -> DiskIndicators {
        DiskIndicators {
            mount_point: mount.to_owned(),
            name: mount.to_owned(),
            total_bytes,
            available_bytes,
            available_ratio: 0.5,
        }
    }

    fn snapshot(
        cpu: Option<CpuIndicators>,
        memory: Option<MemoryIndicators>,
        disks: Option<Vec<DiskIndicators>>,
    ) -> SystemSnapshot {
        SystemSnapshot {
            timestamp_ms: 0,
            core_count: 8,
            uptime_seconds: 3_600,
            cpu,
            memory,
            disks,
            io: None,
        }
    }

    #[test]
    fn disks_are_summed_across_mounts() {
        let indicators = indicators_from(&snapshot(
            None,
            None,
            Some(vec![disk("C:", 100, 40), disk("D:", 200, 10)]),
        ));
        assert_eq!(indicators.disk_total_bytes, 300);
        assert_eq!(indicators.disk_free_bytes, 50);
    }

    #[test]
    fn no_mounts_is_not_a_failure() {
        // 열거는 됐고 마운트가 없다. 사유를 붙이면 멀쩡한 관측이 고장으로 보인다.
        let indicators = indicators_from(&snapshot(None, None, Some(Vec::new())));
        assert!(
            !indicators.degraded_reason.contains("disks"),
            "{}",
            indicators.degraded_reason
        );
    }

    #[test]
    fn a_partial_reading_still_says_what_is_missing() {
        // CPU 만 못 읽었는데 조용히 0 을 보내면 화면은 한가한 호스트를 그린다.
        let indicators = indicators_from(&snapshot(None, Some(memory(16, 8)), Some(Vec::new())));
        assert!(!indicators.is_usable());
        assert_eq!(indicators.degraded_reason, "no reading for: cpu");
        assert_eq!(indicators.memory_total_bytes, 16, "읽힌 것은 그대로 실린다");
    }

    #[test]
    fn a_full_reading_carries_no_reason() {
        let indicators = indicators_from(&snapshot(
            Some(cpu(0.25)),
            Some(memory(16, 8)),
            Some(Vec::new()),
        ));
        assert!(indicators.is_usable());
        assert_eq!(indicators.core_count, 8);
        assert_eq!(indicators.host_uptime_secs, 3_600);
    }

    #[test]
    fn a_failed_read_becomes_a_reason_not_a_silence() {
        // 보고를 멈추면 Solution 은 "지표를 못 읽는 호스트"와 "죽은 호스트"를
        // 구별할 수 없다.
        let mut monitor = StubSystemMonitor::erroring(Vec::new());
        let indicators = read_indicators(&mut monitor);
        assert!(!indicators.is_usable());
        assert!(!indicators.degraded_reason.is_empty());
    }
}
