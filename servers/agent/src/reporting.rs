//! 보고 루프 — **한 번의 틱이 두 방향을 다 쓴다** (TASK-064 슬라이스 ②-b).
//!
//! 틱마다 호스트를 한 번 읽고, 그 한 번 읽은 것을 **위로 보고하고 아래로 밀어 넣는다**:
//!
//! | 방향 | 무엇 | 왜 |
//! |---|---|---|
//! | **위** | `ReportHealth` 스트림 → Solution | 원장의 `state`·`last_seen_at` 이 여기서만 갱신된다 |
//! | **아래** | `PushHostHealth` → 관리 대상들 | 그들의 **자기보호용**이다 — 호스트가 곤란한 것을 그들이 알아야 부하를 스스로 던다 |
//!
//! 두 번 읽지 않는 이유는 비용이 아니라 **일관성**이다. 따로 읽으면 위로 올라간 숫자와
//! 아래로 내려간 숫자가 다른 순간이 생기고, 그 둘을 대조하는 사람이 없는 결함을 본다.
//!
//! # 끊겨도 대리인은 남는다
//!
//! Solution 에 못 붙어도 루프는 돈다 — 재연결을 기다리는 동안에도 **아래로는 계속
//! 밀어 넣는다.** 상위와의 단절이 관리 대상의 자기보호까지 끊으면, 정작 호스트가
//! 힘들 때 아무도 모른다 (ADR-048 — 상위와 끊겨도 위임 범위는 끝낸다).

use std::time::Duration;

use tokio::sync::watch;

use probe_proto::agent as pb;
use probe_proto::agent::agent_reporting_service_client::AgentReportingServiceClient;
use probe_proto::managedsw as mpb;

use crate::control::AgentControl;
use crate::health::{self, HostIndicators};

/// 기본 보고 주기. **주기를 agent 가 정하는 이유** = Solution 은 이 agent 가 얼마나
/// 자주 말해야 하는지를 agent 보다 잘 알지 못한다(`HealthAck` 이 주기를 안 돌려주는
/// 것과 같은 근거).
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(15);

/// 재연결 대기. 짧으면 죽은 Solution 에 폭풍을 만들고, 길면 복구가 늦다.
pub const RECONNECT_DELAY: Duration = Duration::from_secs(5);

/// 위 축이 받는 모양. **총량 셋은 안 싣는다** (TASK-167 잔여 · Master #144 ④).
///
/// 프레임은 초 단위로 나가고 총량·코어 수는 사람이 기계를 열 때 변한다 — 수명이
/// 다른 값을 같은 주기에 실으면 그 차이만큼이 **상시 대역**이다. Solution 은 그
/// 사양을 이미 원장에 들고 있으므로(`sw_instances.host_info`) 여기서는
/// `host_info_revision` 한 칸이 *"네가 캐시한 것이 아직 맞다"* 를 말하면 된다.
fn host_to_proto(host: &HostIndicators) -> pb::HostIndicators {
    pb::HostIndicators {
        cpu_utilization: host.cpu_utilization,
        memory_used_bytes: host.memory_used_bytes,
        disk_free_bytes: host.disk_free_bytes,
        host_uptime_secs: host.host_uptime_secs,
        degraded_reason: host.degraded_reason.clone(),
        host_info_revision: host.host_info_revision.clone(),
    }
}

/// 아래 축이 받는 모양. 위로 가는 것과 **같은 관측**에서 나온다.
///
/// ⚠ **여기는 총량을 그대로 싣는다** — 위 축에서 뺀 것과 대칭이 아니라서 눈에
/// 걸리지만, 이유가 다르다: 관리 대상은 이 숫자로 **자기 부하를 던다.** 비율을
/// 내려면 총량이 필요하고, 아래 축에는 `GetHostInfo` 를 부를 통로가 없다
/// (`managed_sw.proto` 는 **import 0** 이고 벤더가 받는 유일한 파일이다).
fn host_to_peer(host: &HostIndicators, request_id: String) -> mpb::HostHealth {
    mpb::HostHealth {
        request_id,
        // 아래 축 계약은 퍼센트로 말한다(0~100). 위 축은 비율(0~1)이다 — 두 계약이
        // 다르게 적혀 있으므로 **여기서 변환하고, 양쪽 다 자기 계약대로** 둔다.
        cpu_percent: host.cpu_utilization * 100.0,
        memory_total_bytes: host.memory_total_bytes,
        memory_used_bytes: host.memory_used_bytes,
        disk_total_bytes: host.disk_total_bytes,
        disk_free_bytes: host.disk_free_bytes,
        host_uptime_secs: host.host_uptime_secs,
    }
}

/// 지표를 못 읽었으면 아래로는 **밀지 않는다.**
///
/// 위로는 사유를 실어 보낸다(*"연락은 되는데 관측이 고장 났다"* 는 정보다). 아래로는
/// 다르다 — 관리 대상은 이 숫자로 **부하를 던다.** 0 을 받으면 *"호스트가 한가하다"*
/// 로 읽고 오히려 더 받아들인다. 못 읽었으면 아무 말도 안 하는 쪽이 옳다.
#[must_use]
pub fn should_push_down(host: &HostIndicators) -> bool {
    host.is_usable()
}

/// 지표 샘플러를 **전용 OS 스레드**에 세우고 최신 값을 보는 창을 돌려준다.
///
/// `sysinfo` 백엔드는 `Send` 가 아니다 — 플랫폼 핸들을 들고 있어서 스레드를 못
/// 건넌다. 그래서 **스레드 안에서 만든다**(그 제약이 오히려 맞는 형상이다: 표본
/// 추출은 블로킹이고 보고는 비동기다).
///
/// `watch` 인 이유는 **최신 값만 의미가 있어서**다. 큐였다면 샘플러가 느린 동안
/// 밀린 표본이 쌓이고, 보고는 이미 지난 순간의 CPU 를 뒤늦게 흘린다.
///
/// # 정체는 한 번만 읽는다
///
/// `platform()` 은 NIC 와 마운트를 열거하므로 틱마다 부르면 그 자체가 부하다.
/// 그리고 이 값들이 바뀌려면 **기계를 열어야 하고**(RAM 증설·디스크 교체·OS
/// 업그레이드) 그러려면 전원이 내려가므로 **agent 도 함께 재시작한다** — 즉
/// 샘플러 수명 안에서 변할 수 있는 값이 아니다. 한 번 읽어 도장처럼 찍는다.
pub fn spawn_sampler<F, M>(make: F, interval: Duration) -> watch::Receiver<HostIndicators>
where
    F: FnOnce() -> Option<M> + Send + 'static,
    M: probe_system::SystemMonitorPort,
{
    let (tx, rx) = watch::channel(HostIndicators::degraded("no reading yet"));
    std::thread::spawn(move || {
        let Some(mut monitor) = make() else {
            let _ = tx.send(HostIndicators::degraded("no system monitor on this host"));
            return;
        };

        // 못 읽으면 빈 문자열이다 — **틀린 리비전을 만들지 않는다.** 받는 쪽은
        // 빈 값을 *"모른다"* 로 읽고 캐시를 그대로 두며, 어긋났다고 오해하지 않는다.
        let revision = match monitor.platform() {
            Ok(info) => crate::hostinfo::revision(&info),
            Err(e) => {
                tracing::warn!(error = %e, "agent: cannot describe this host — frames carry no revision");
                String::new()
            }
        };

        loop {
            let frame =
                health::read_indicators(&mut monitor).with_host_info_revision(revision.clone());
            if tx.send(frame).is_err() {
                return; // 보는 쪽이 사라졌다
            }
            std::thread::sleep(interval);
        }
    });
    rx
}

/// 한 틱 — 최신 관측 하나, 두 방향.
///
/// 프레임을 돌려주는 이유는 **보내는 일과 만드는 일을 가르기 위해서**다. 스트림이
/// 끊겨 있어도 프레임은 만들어지고 아래로는 나간다.
pub async fn tick(
    control: &AgentControl,
    host: &HostIndicators,
    request_id: &str,
) -> pb::HealthReport {
    if should_push_down(host) {
        let payload = host_to_peer(host, request_id.to_owned());
        for peer in control.peers() {
            // 실패해도 할 일이 없다 — 다음 틱에 다시 보낸다. 관리 대상이 죽어
            // 있는 것은 위 축이 이미 `Unreachable` 로 말한다.
            let _ = peer.push_host_health(payload.clone()).await;
        }
    }

    pb::HealthReport {
        envelope: None,
        agent_id: control.identity().agent_id.to_string(),
        host_name: control.identity().host_name.clone(),
        host: Some(host_to_proto(host)),
        managed: control.managed_snapshot().await,
        agent_uptime_secs: control.uptime_secs(),
    }
}

/// Solution 에 붙어 프레임을 흘린다. **끊기면 다시 붙는다.**
///
/// 이 함수는 돌아오지 않는다 — 프로세스가 사는 동안 돈다.
pub async fn run(
    control: std::sync::Arc<AgentControl>,
    host: watch::Receiver<HostIndicators>,
    endpoint: String,
    interval: Duration,
) -> ! {
    let mut sequence: u64 = 0;
    loop {
        // 채널은 게으르게 연다. 붙지 않아도 아래 축 밀어넣기는 계속 돌아야 하므로
        // **연결 실패가 루프를 멈추면 안 된다.**
        let channel = match probe_tls::grpc::endpoint(&endpoint) {
            Ok(ep) => ep.connect_lazy(),
            Err(e) => {
                tracing::error!(error = %e, %endpoint, "agent: unusable reporting endpoint");
                // 주소가 틀린 것은 다음 틱에도 틀리다. 그래도 아래 축은 살려 둔다.
                loop {
                    sequence += 1;
                    // 가드를 await 너머로 들고 가지 않는다 — `watch` 는 동기 락이다.
                    let snapshot = host.borrow().clone();
                    let _ = tick(&control, &snapshot, &format!("t-{sequence}")).await;
                    tokio::time::sleep(interval).await;
                }
            }
        };

        let (tx, rx) = tokio::sync::mpsc::channel::<pb::HealthReport>(4);
        let control_for_stream = std::sync::Arc::clone(&control);
        let stream_endpoint = endpoint.clone();
        let sender = tokio::spawn(async move {
            let mut client = AgentReportingServiceClient::new(channel);
            match client
                .report_health(tokio_stream::wrappers::ReceiverStream::new(rx))
                .await
            {
                Ok(ack) => tracing::info!(
                    frames = ack.into_inner().accepted_frames,
                    "agent: reporting stream closed"
                ),
                Err(status) => tracing::warn!(
                    endpoint = %stream_endpoint,
                    code = %status.code(),
                    "agent: reporting stream ended — retrying"
                ),
            }
            drop(control_for_stream);
        });

        // 스트림이 살아 있는 동안 틱을 흘린다.
        loop {
            sequence += 1;
            let snapshot = host.borrow().clone();
            let frame = tick(&control, &snapshot, &format!("t-{sequence}")).await;
            if tx.send(frame).await.is_err() {
                // 받는 쪽이 사라졌다 = 스트림이 끊겼다. 밖으로 나가 다시 붙는다.
                break;
            }
            tokio::time::sleep(interval).await;
        }

        drop(tx);
        let _ = sender.await;
        tokio::time::sleep(RECONNECT_DELAY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usable() -> HostIndicators {
        HostIndicators {
            cpu_utilization: 0.5,
            memory_total_bytes: 16,
            memory_used_bytes: 8,
            ..HostIndicators::default()
        }
    }

    #[test]
    fn a_degraded_reading_is_not_pushed_down() {
        // 0 을 받은 관리 대상은 "호스트가 한가하다"로 읽고 더 받아들인다.
        assert!(!should_push_down(&HostIndicators::degraded("no backend")));
        assert!(should_push_down(&usable()));
    }

    #[test]
    fn the_two_axes_keep_their_own_units() {
        // 위 축은 비율, 아래 축은 퍼센트 — 계약이 그렇게 적혀 있고, 변환은 여기서 한다.
        let host = usable();
        assert!((host_to_proto(&host).cpu_utilization - 0.5).abs() < f64::EPSILON);
        assert!((host_to_peer(&host, "r".into()).cpu_percent - 50.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_degraded_reason_survives_to_the_upper_axis() {
        // 위로는 사유를 실어 보낸다 — "연락은 되는데 관측이 고장 났다"는 정보다.
        let proto = host_to_proto(&HostIndicators::degraded("no reading for: cpu"));
        assert_eq!(proto.degraded_reason, "no reading for: cpu");
    }

    #[test]
    fn the_lower_axis_still_gets_the_totals() {
        // 위 축에서 뺀 것을 여기서도 빼면 관리 대상이 비율을 못 낸다 — 총량이
        // 없으면 "8GB 쓰는 중"이 한가한 건지 꽉 찬 건지 알 수 없다.
        let peer = host_to_peer(&usable(), "r".into());
        assert_eq!(peer.memory_total_bytes, 16);
        assert_eq!(peer.memory_used_bytes, 8);
    }

    #[test]
    fn the_revision_rides_even_on_a_degraded_frame() {
        // 지표 관측이 고장 난 것과 기계가 무엇인지는 다른 사실이다. 사유를 든
        // 프레임이 정체까지 잃으면, 받는 쪽은 멀쩡한 캐시를 의심하게 된다.
        let host = HostIndicators::degraded("no backend").with_host_info_revision("cafef00d");
        let proto = host_to_proto(&host);
        assert_eq!(proto.host_info_revision, "cafef00d");
        assert_eq!(proto.degraded_reason, "no backend");
    }

    #[test]
    fn the_sampler_stamps_frames_with_the_revision_even_when_the_reading_fails() {
        use probe_system::stub::StubSystemMonitor;

        let machine = probe_system::PlatformInfo {
            os: "linux".to_owned(),
            arch: "aarch64".to_owned(),
            os_version: Some("6.3.0".to_owned()),
            os_name: Some("Ubuntu".to_owned()),
            host_name: Some("R-110".to_owned()),
            cpu_model: Some("Stub CPU".to_owned()),
            core_count: 8,
            memory_total_bytes: 32,
            disk_total_bytes: 512,
            mac_addresses: vec!["02:00:00:00:00:09".to_owned()],
        };
        let expected = crate::hostinfo::revision(&machine);

        // 큐가 비어 있어 `snapshot()` 은 실패하지만 `platform()` 은 답한다 —
        // 관측이 고장 나도 정체는 말한다는 것이 이 테스트가 잡는 것이다.
        let rx = spawn_sampler(
            move || Some(StubSystemMonitor::erroring(Vec::new()).with_platform(machine)),
            Duration::from_millis(5),
        );

        // 채널 초기값은 "아직 안 읽었다"라 첫 표본이 설 때까지 기다린다.
        let mut frame = rx.borrow().clone();
        for _ in 0..200 {
            if !frame.host_info_revision.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
            frame = rx.borrow().clone();
        }

        assert_eq!(
            frame.host_info_revision, expected,
            "샘플러가 GetHostInfo 와 같은 값을 찍어야 한다"
        );
        assert!(!frame.is_usable(), "관측은 실패한 프레임이어야 한다");
    }
}
