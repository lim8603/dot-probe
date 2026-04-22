# TASK-100: probe-system — OS 모니터링 유틸 (CPU/메모리/디스크/load average/uptime, sysinfo 래핑)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-100 |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라) |
| 관련 ADR | ADR-006 §4 (Robot Port Architecture — probe-system), ADR-004 (Hexagonal — Port trait 선택) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done** |
| 시작일 | 2026-04-22 (#047) |
| 완료일 | 2026-04-22 (#047) |
| 의존 | 없음 (신규 크레이트) |
| 후속 의존자 | TASK-064 (servers/agent, MS-008) + Robot Server 자기 보호 경로 |

---

## 의도

Agent 의 서버 전파용 헬스 리포트 + Robot Server 의 자기 보호 경로 양쪽에서 공용 사용할 OS 리소스 모니터링 유틸을 신설한다. 외부 `sysinfo` 크레이트를 래핑하되, Probe 전체 port-trait 패턴 (`BmsPort` / `ContactorPort`) 과 정합을 맞춘다.

**핵심 철학**: probe-system 은 **pure data producer** 이며, 이벤트 emit / threshold 평가 / alarm 분기는 모두 소비자(Agent / Robot Server) 책임.

---

## 본질 결정 (세션 #047, Human 승인)

| Q# | 결정 | 근거 |
|----|------|------|
| Q1 | API 형태 = **pull-only** (`fn snapshot() -> Result<SystemSnapshot, SystemError>`) | 호출자가 주기 제어 (1~5 Hz slow thread / Agent scheduler). push/subscription 은 후속 TASK 에서 필요 시 추가 |
| Q2 | 수집 항목 = **CPU + Memory + Disk + Load average + Uptime** | ADR-006 §4 원 범위 확장. sysinfo 래핑이면 Phase C 에서 한 번에 마무리 가능 |
| Q3 | Trait 추상화 = **`SystemMonitorPort` trait + `SysinfoBackend` impl + `StubSystemMonitor`** | Probe 전체 패턴 정합 (BmsPort/ContactorPort). 테스트 격리 + 향후 플랫폼별 backend 교체 여지 |
| Q4 | 에러 처리 = **항목별 `Option<T>` 부분 실패 허용** + **top-level `SystemError`** | CPU/Memory 성공이면 헬스 리포트 의미 있음. disk enumeration 실패 등은 per-field `None` |
| Q5 | probe-event 연동 = **자체 타입만, probe-system 에는 event variant 도입 안 함** | Producer/Consumer 분리 — Robot Server 는 AlarmGrade 경로, Agent 는 telemetry 경로. 이벤트 의미가 달라 producer 가 variant 를 강제하면 consumer 의미론 손상 (Human 직감 반영) |
| Q6 | serde = **`#[derive(Serialize, Deserialize)]` 내장** | Agent JSON 리포트 직접 소비, gRPC proto 매핑도 쉬움. workspace serde 의존 이미 존재 |

### Windows load average 관련 보조 결정

- `sysinfo::System::load_average()` 는 Windows 에서도 작동하나 `\System\Cpu Queue Length` PDH counter 기반 근사 — Unix runnable task count 와 의미 상이
- `LoadAverage` 필드는 `Option` 이 아닌 raw `LoadAverage` (전 플랫폼 값 반환, 초기화 실패 시 `0.0` fallback)
- 플랫폼 의미 차이를 타입 doc 에 명시, 소비자 threshold 는 플랫폼별 캘리브레이션

---

## 위치 / 크레이트 구조

`core/probe-system/` 신규 크레이트. ADR-006 §4 에 명시된 위치 그대로.

```
core/probe-system/
├── Cargo.toml
└── src/
    ├── lib.rs               (SystemMonitorPort trait + pub use)
    ├── types.rs             (SystemSnapshot / CpuStat / MemoryStat / DiskStat / LoadAverage)
    ├── error.rs             (SystemError)
    ├── stub.rs              (StubSystemMonitor — deterministic fixture, wasm-safe)
    └── sysinfo_backend.rs   (SysinfoBackend — cfg-gated off wasm)
```

- workspace `Cargo.toml` member 1 추가
- `sysinfo = "0.38"` target-gated dependency (`cfg(not(target_arch = "wasm32"))`)
- ADR-013 Amendment 불필요 — 기존 `core/` 슬롯에 해당

---

## Phase 실행 결과

### Phase A — 크레이트 신설
- `core/probe-system/Cargo.toml` + `src/lib.rs` 생성
- workspace members 에 `core/probe-system` 추가
- `sysinfo = "0.38"` target-gated dep 등록

### Phase B — 타입 + trait + error
- `SystemSnapshot` (timestamp_ms / cpu / memory / disks / load_average / uptime_seconds)
- `CpuStat` (core_count, global_usage_percent)
- `MemoryStat` (total/used/available/swap_total/swap_used — 전부 bytes u64)
- `DiskStat` (mount_point, name, total_bytes, available_bytes)
- `LoadAverage { one, five, fifteen }` — Windows 의미 차이 doc 명시
- `SystemError` (`BackendInit` / `Refresh`) — per-field 실패는 Option, top-level 은 Result
- `SystemMonitorPort::snapshot(&mut self) -> Result<SystemSnapshot, SystemError>` trait

### Phase C — sysinfo backend + stub
- `SysinfoBackend::new()` — `System::new_all()` + `Disks::new_with_refreshed_list()` + `Instant` epoch 고정
- `collect_cpu` / `collect_memory` / `collect_disks` 분리 (per-field refresh)
- `System::load_average()` + `System::uptime()` 그대로 반영
- `timestamp_ms = epoch.elapsed().as_millis() as u64` — SAFETY 주석 (584M 년 bound) + fn-level `#[allow(cast_possible_truncation)]`
- `StubSystemMonitor::repeating` / `::erroring` 두 모드 + `StubExhaustion` enum
  - `repeating`: queue 소진 시 마지막 snapshot 반복
  - `erroring`: queue 소진 시 `SystemError::Refresh`
  - wasm 타겟에서도 컴파일 가능 (OS syscall 없음)

### Phase D — 문서화 + clippy 0
- `#![deny(missing_docs)]` crate-level
- 모든 public 타입 / 함수 doc 작성 (`# Errors` 섹션 포함)
- `#[allow(clippy::cast_possible_truncation)]` 1건 fn-level (`SysinfoBackend::snapshot` timestamp), SAFETY 주석 부착
- `#[allow(clippy::float_cmp)]` 1건 test fn-level (`cpu_stat_accepts_fractional_usage`), RATIONALE bit-exact sentinel
- `cargo clippy --workspace --all-targets -- -D warnings` → **0 warnings** (Appendix C.8 regression 없음)

### Phase E — 문서 동기화
- `task_registry.md` TASK-100 상태 `Planned → Done`
- `milestones/MS-004_Robot_Control_Enrichment.md` Phase 5 TASK-100 `Done` + 비고
- `project_state.md` / `my_state.md` 갱신
- 세션 로그 #047 에 실행 요약

---

## 산출물

### 코드 (6 files, +~700 LOC)

| 파일 | 역할 |
|------|------|
| `core/probe-system/Cargo.toml` | 크레이트 manifest, target-gated sysinfo |
| `core/probe-system/src/lib.rs` | Crate doc + `SystemMonitorPort` trait + pub use |
| `core/probe-system/src/types.rs` | `SystemSnapshot` + 5 field 타입 + types unit tests 6 |
| `core/probe-system/src/error.rs` | `SystemError` enum (`BackendInit` / `Refresh`) |
| `core/probe-system/src/stub.rs` | `StubSystemMonitor` + `StubExhaustion` enum + stub unit tests 10 |
| `core/probe-system/src/sysinfo_backend.rs` | `SysinfoBackend` real impl + sysinfo unit tests 3 |
| `Cargo.toml` (workspace) | members 추가 |

### 테스트

- `probe-system` 19 신규 tests (types 6 + stub 10 + sysinfo backend 3)
- workspace 합계: **1162 → 1181 tests pass** (+19, 회귀 0)

### 검증 4항 (Appendix C.8 regression-gate 유지)

- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** ✓
- `cargo test --workspace`: **1181 passed / 0 failed / 2 ignored** ✓
- `cargo fmt --all -- --check`: clean ✓
- `cargo build --workspace`: clean ✓

---

## 소비자 사용 예시 (참고)

### Agent (MS-008 TASK-064)
```rust
use probe_system::{SysinfoBackend, SystemMonitorPort};

let mut monitor = SysinfoBackend::new()?;
loop {
    let snap = monitor.snapshot()?;
    grpc_client.push_health(snap).await?;  // Agent 는 serde JSON/proto 로 그대로 전파
    tokio::time::sleep(Duration::from_secs(5)).await;
}
```

### Robot Server 자기 보호 (향후)
```rust
let snap = monitor.snapshot()?;
if let Some(cpu) = snap.cpu {
    if cpu.global_usage_percent > 90.0 {
        alarm_manager.raise(AlarmGrade::Warning, "cpu_sustained_high");
    }
}
```

**주의**: `snapshot()` 은 수 ms 의 syscall 을 수반함. 100Hz safety_thread 에서 직접 호출하지 말 것. 1~5Hz slow thread 또는 별도 Agent scheduler 에서 호출.

---

## 이월 / 후속 TASK Input

- **TASK-064 (Agent)** 진입 시점에 `probe-system` 을 dep 추가하고 `SysinfoBackend` + gRPC proto 매핑 구현
- **Robot Server 자기 보호 경로** 는 별도 TASK (MS-004 확장 또는 MS-005 Fleet 통합 시점) 으로 예정 — 본 TASK 범위 외
- Windows 환경 load_average threshold 캘리브레이션은 TASK-064 구현 시 실측 기반으로 결정
- 향후 Network / Process count 필드 확장은 별도 TASK (Q2 결정 시 명시적 범위 외로 제외)

---

## Review Findings

없음 (세션 내 단일 사이클 close-out, 향후 Human Review Pass 시 추가).
