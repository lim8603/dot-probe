# TASK-100: probe-system — OS 모니터링 유틸 (정규화 인디케이터, sysinfo 래핑)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-100 |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라) |
| 관련 ADR | ADR-006 §4 (Robot Port Architecture — probe-system), ADR-004 (Hexagonal — Port trait = adapter 에서 플랫폼 차이 흡수) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done** (redesigned mid-session 2026-04-22 #047) |
| 시작일 | 2026-04-22 (#047) |
| 완료일 | 2026-04-22 (#047) |
| 의존 | 없음 (신규 크레이트) |
| 후속 의존자 | TASK-064 (servers/agent, MS-008) + Robot Server 자기 보호 경로 |

---

## 의도

Agent 의 서버 전파용 헬스 리포트 + Robot Server 의 자기 보호 경로 양쪽에서 공용 사용할 OS 리소스 모니터링 유틸을 신설한다. 외부 `sysinfo` 크레이트를 래핑하되, **플랫폼별 의미 차이를 probe-system 이 흡수**하여 소비자가 OS 에 관계없이 동일한 임계값 정책을 쓸 수 있도록 한다.

**핵심 철학**: probe-system 은 **pure data producer** (side-effect 없음, 이벤트 emit / threshold 평가 / alarm 분기는 소비자 책임) 이지만 **raw 가 아니다** — Hexagonal adapter 로서 플랫폼 의미 정규화가 본질적 책임.

---

## 본질 결정 (세션 #047, Human 승인)

### 1차 본질 결정 (Q1~Q6, 구현 전)

| Q# | 결정 | 근거 |
|----|------|------|
| Q1 | API 형태 = **pull-only** (`fn snapshot() -> Result<SystemSnapshot, SystemError>`) | 호출자가 주기 제어 (1~5 Hz slow thread / Agent scheduler). push/subscription 은 후속 TASK 에서 필요 시 추가 |
| Q2 | 수집 항목 = **CPU + Memory + Disk + CPU pressure + Uptime** (+ I/O 추후) | 원 범위 CPU/Memory/Disk 확장. I/O saturation 은 sysinfo 0.38 미지원으로 후속 이월 |
| Q3 | Trait 추상화 = **`SystemMonitorPort` trait + `SysinfoBackend` impl + `StubSystemMonitor`** | Probe 전체 패턴 정합. 테스트 격리 + 향후 플랫폼별 backend 교체 여지 |
| Q4 | 에러 처리 = **항목별 `Option<T>` 부분 실패 허용** + **top-level `SystemError`** | 부분 실패 허용으로 리포트 robustness 확보 |
| Q5 | probe-event 연동 = **자체 타입만** | Producer/Consumer 분리. 이벤트 의미는 consumer 별 (Robot Server AlarmGrade vs Agent telemetry) |
| Q6 | serde = **`#[derive(Serialize, Deserialize)]` 내장** | Agent JSON/gRPC 직접 소비 |

### 2차 재설계 본질 결정 (Q7, 구현 중간)

세션 내 Human 이 "소비자가 플랫폼 분기를 하면 추상화 실패. Agent 의 본질 역할이 이 정규화 아닌가?" 라고 지적 → AI 초기안 (`LoadAverage { one, five, fifteen }` raw 필드) 전면 폐기.

**Q7**: probe-system 의 "pure data producer" 정의를 확장 — **side-effect 는 없으나, 플랫폼 의미 차이는 probe-system 이 정규화**하고, 소비자에게는 **OS-무관한 단일 의미의 지표**만 노출한다. 5/15분 load average 처럼 소비자가 요청하지 않는 raw 필드는 제거 (Agent 는 원격 측 시계열에서 집계).

**소비자 요구 역순 설계 결과 — 지표 카탈로그**:

| 소비자 질문 | 지표 | 범위 | 의미 |
|-------------|------|------|------|
| "CPU 바쁜가?" | `cpu.utilization` | `[0.0, 1.0]` | 전체 코어 non-idle 비율 |
| "CPU 수요가 공급 초과?" | `cpu.pressure` | `[0.0, ∞)` | 초과 대기 비율 (1.0 = 코어 수 한 묶음만큼 대기) |
| "메모리 여유?" | `memory.available_ratio` | `[0.0, 1.0]` | `available / total` |
| "스와핑 중?" | `memory.swap_in_use_ratio` | `Option<[0.0, 1.0]>` | swap 없으면 None |
| "디스크 차고 있나?" | `disks[].available_ratio` | `[0.0, 1.0]` | per-mount `available / total` |
| "스토리지 병목?" | `io.saturation` | `Option<[0.0, 1.0]>` | **1차 구현 `None`** (후속 TASK) |
| "몇 시간 켜져 있나?" | `uptime_seconds` | `u64` | raw |

**플랫폼 정규화 전략 — `cpu.pressure`** (핵심 난이도 지점):

| 플랫폼 | sysinfo 원본 | 정규화 공식 | 의미 근거 |
|--------|--------------|-------------|-----------|
| Unix (Linux/macOS/BSD) | `loadavg.one` (R+D 프로세스 count) | `max(0, load / core - 1.0)` | Unix steady-state 는 `load == core_count` 이 "포화 무대기" — baseline 차감으로 "초과 backlog" 만 추출 |
| Windows | `load_average.one` = `\System\Cpu Queue Length` PDH (실행 중 스레드 제외) | `max(0, queue / core)` | 이미 "대기만" 이므로 baseline 차감 불필요. queue == core → pressure 1.0 (코어 수만큼 대기) |

**한계**: 두 정의가 exact 수학적 일치는 아님 (Unix 는 I/O wait 포함 / Windows 는 CPU 큐만). 실무적 임계값 (≤ 0.3 정상, > 1.0 위험) 은 수렴. 엄밀 비교가 필요하면 `cpu.global_usage_raw_percent` 참조. I/O wait 은 `io.saturation` 으로 분리 (후속).

**추천 임계값 (플랫폼 무관)**:

| 지표 | Caution | Warning | Danger |
|------|---------|---------|--------|
| `cpu.utilization` | > 0.70 | > 0.85 | > 0.95 sustained 30s+ |
| `cpu.pressure` | > 0.3 | > 0.7 | > 1.0 |
| `memory.available_ratio` | < 0.20 | < 0.10 | < 0.05 |
| `memory.swap_in_use_ratio` | > 0.10 | > 0.30 | > 0.50 |
| `disk.available_ratio` | < 0.20 | < 0.10 | < 0.05 |

---

## 위치 / 크레이트 구조

`core/probe-system/` 신규 크레이트. ADR-006 §4 에 명시된 위치 그대로.

```
core/probe-system/
├── Cargo.toml
└── src/
    ├── lib.rs               (SystemMonitorPort trait + 지표 카탈로그 + 임계값 가이드 + pub use)
    ├── types.rs             (SystemSnapshot / CpuIndicators / MemoryIndicators / DiskIndicators / IoIndicators)
    ├── error.rs             (SystemError)
    ├── stub.rs              (StubSystemMonitor — deterministic fixture, wasm-safe)
    └── sysinfo_backend.rs   (SysinfoBackend — cfg-gated off wasm, 플랫폼 정규화 수행)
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

### Phase B — 타입 + trait + error (1차 + 2차 redesign)
- `SystemSnapshot` (timestamp_ms / core_count / uptime_seconds / cpu / memory / disks / io)
  - `core_count` / `uptime_seconds` 를 snapshot 루트로 승격 (Q7 의 소비자 질문 매핑 반영)
- `CpuIndicators` (utilization / pressure / global_usage_raw_percent)
  - `LoadAverage { one, five, fifteen }` 폐기, `pressure` 단일 정규화 지표로 수렴
- `MemoryIndicators` (total/used/available/ratio/swap_total/swap_used/swap_in_use_ratio)
- `DiskIndicators` (mount_point/name/total/available/ratio)
- `IoIndicators` (saturation) — 1차 구현에서 `SystemSnapshot::io` 는 항상 `None`
- `SystemError` (`BackendInit` / `Refresh`) — per-field 실패는 Option, top-level 은 Result
- `SystemMonitorPort::snapshot(&mut self) -> Result<SystemSnapshot, SystemError>` trait

### Phase C — sysinfo backend + stub
- `SysinfoBackend::new()` — `System::new_all()` + `Disks::new_with_refreshed_list()` + `Instant` epoch 고정
- `build_cpu_indicators` / `build_memory_indicators` / `build_disk_indicators` 헬퍼 분리
- 플랫폼 정규화: `platform_cpu_pressure()` 자유 함수로 분리 (Unix / Windows cfg-gated), 단위 테스트 용이
- `timestamp_ms = epoch.elapsed().as_millis() as u64` — SAFETY 주석 + fn-level `#[allow(cast_possible_truncation)]`
- `StubSystemMonitor::repeating` / `::erroring` 두 모드 + `StubExhaustion` enum (wasm 컴파일 가능)

### Phase D — 문서화 + clippy 0
- `#![deny(missing_docs)]` crate-level
- crate-level doc 에 지표 카탈로그 + 임계값 가이드 표 + 플랫폼 정규화 공식
- `cast_precision_loss` fn-level `#[allow]` 4건 + SAFETY 주석 (core_count / byte ratio 3건)
- `cargo clippy --workspace --all-targets -- -D warnings` → **0 warnings** (Appendix C.8 regression-gate 유지)

### Phase E — 문서 동기화
- `task_registry.md` TASK-100 `Done` + redesign 요약
- `milestones/MS-004_Robot_Control_Enrichment.md` Phase 5 TASK-100 `Done`
- `project_state.md` / `my_state.md` 갱신
- `tasks/TASK-100.md` (본 문서) 에 1차 + 2차 본질 결정 보존

---

## 산출물

### 코드 (6 files, +~900 LOC, redesign 포함)

| 파일 | 역할 |
|------|------|
| `core/probe-system/Cargo.toml` | 크레이트 manifest, target-gated sysinfo |
| `core/probe-system/src/lib.rs` | Crate doc + 지표 카탈로그 + 임계값 가이드 + `SystemMonitorPort` trait |
| `core/probe-system/src/types.rs` | `SystemSnapshot` + 4 indicator 타입 + types unit tests 8 |
| `core/probe-system/src/error.rs` | `SystemError` enum (`BackendInit` / `Refresh`) |
| `core/probe-system/src/stub.rs` | `StubSystemMonitor` + `StubExhaustion` + stub unit tests 10 |
| `core/probe-system/src/sysinfo_backend.rs` | `SysinfoBackend` real impl + `platform_cpu_pressure` + sysinfo unit tests 9 |
| `Cargo.toml` (workspace) | members 추가 |

### 테스트

- `probe-system` 27 신규 tests (types 8 + stub 10 + sysinfo backend 9)
  - sysinfo backend 의 pressure 산술 검증: 포화 지점 / 오버서브스크립션 / 코어 0 clamp / 경부하 non-negative
- workspace 합계: **1162 → 1189 tests pass** (+27, 회귀 0)

### 검증 4항 (Appendix C.8 regression-gate 유지)

- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** ✓
- `cargo test --workspace`: **1189 passed / 0 failed / 2 ignored** ✓
- `cargo fmt --all -- --check`: clean ✓
- `cargo build --workspace`: clean ✓

---

## 소비자 사용 예시 (플랫폼 무관)

### Agent (MS-008 TASK-064) → 서버 telemetry
```rust
use probe_system::{SysinfoBackend, SystemMonitorPort};

let mut monitor = SysinfoBackend::new()?;
loop {
    let snap = monitor.snapshot()?;
    grpc_client.push_health(snap).await?;  // serde JSON/proto 그대로
    tokio::time::sleep(Duration::from_secs(5)).await;
}
```

### Robot Server 자기 보호 (향후) — **플랫폼 분기 없음**
```rust
let snap = monitor.snapshot()?;
if let Some(cpu) = snap.cpu {
    if cpu.pressure > 1.0 {
        alarm_manager.raise(AlarmGrade::Warning, "cpu_oversubscribed");
    }
    if cpu.utilization > 0.95 {
        alarm_manager.raise(AlarmGrade::Caution, "cpu_hot");
    }
}
if let Some(mem) = snap.memory
    && mem.available_ratio < 0.05 {
    alarm_manager.raise(AlarmGrade::Danger, "mem_exhausted");
}
```

**주의**: `snapshot()` 은 수 ms 의 syscall 을 수반함. 100Hz safety_thread 에서 직접 호출하지 말 것. 1~5Hz slow thread 또는 별도 Agent scheduler 에서 호출.

---

## 이월 / 후속 TASK Input

- **TASK-064 (Agent)** 진입 시점에 `probe-system` 을 dep 추가하고 `SysinfoBackend` + gRPC proto 매핑 구현
- **TASK-100-followup 후보 — I/O saturation 구현**:
  - Linux: `/proc/pressure/io` (PSI, 커널 4.20+) 파싱 또는 `/proc/stat` iowait 추출
  - Windows: `windows` crate PDH query `\PhysicalDisk(_Total)\% Disk Time` 또는 `Avg. Disk Queue Length`
  - 정규화 단위 `[0.0, 1.0]` 로 맞춰 `IoIndicators::saturation` 채우기
- **Robot Server 자기 보호 경로**는 별도 TASK (MS-004 확장 또는 MS-005 Fleet 통합 시점) 으로 예정
- Windows `cpu.pressure` 공식의 실측 캘리브레이션은 TASK-064 구현 시 실환경 로그 기반으로 조정 여지
- 향후 Network / Process count 필드 확장은 별도 TASK

---

## Review Findings

없음 (세션 내 단일 사이클 close-out + mid-session redesign 포함. Human Review Pass 는 TASK-064 연결 시점에 수행).
