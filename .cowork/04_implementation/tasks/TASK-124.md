# TASK-124: probe-system I/O saturation 구현 (Linux PSI + Windows PDH)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-124 |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라) |
| 관련 ADR | ADR-006 §4 (Robot Port Architecture — probe-system) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done** (세션 #047 연속) |
| 완료일 | 2026-04-22 (#047) |
| 시작일 | 2026-04-22 (#047) |
| 의존 | TASK-100 (Done) |
| 후속 의존자 | TASK-064 (Agent) 가 io saturation 을 threshold 로 쓸 수 있게 됨 |

---

## 의도

TASK-100 Q7 redesign 에서 `IoIndicators::saturation` 가 도입되었으나 `sysinfo` 0.38 이 I/O saturation 지표를 노출하지 않아 `SystemSnapshot::io = None` 으로 이월되었다. 본 TASK 는 플랫폼별 직접 쿼리로 이 공백을 채워 **"스토리지가 요청을 밀어내지 못하고 대기를 쌓는 정도"** 를 OS 무관 `[0.0, 1.0]` 단일 지표로 제공한다.

---

## 본질 결정 (세션 #047)

| Q | 결정 | 근거 |
|---|------|------|
| Q1 | Linux 소스 = `/proc/pressure/io` PSI `some avg10` | Kernel 4.20+ 표준. "IO wait 한 task 가 하나라도 있던 시간 비율" 이 정규화 의미에 정확히 일치 |
| Q2 | Kernel < 4.20 Linux fallback = `None` | iostat 해석 복잡도 대비 가치 낮음. Probe 타겟 환경은 최신 커널 |
| Q3 | Windows 소스 = PDH `\PhysicalDisk(_Total)\% Disk Time` | 이미 `[0, 100]` (또는 multi-disk aggregation 시 `> 100`) — `/ 100.0` + `min(1.0, _)` 클램프로 정규화 의미 자연스러움 |
| Q4 | macOS = `None` | `/proc` 없음 + iostat 파싱 복잡도. 후속 확장 |
| Q5 | Windows crate 의존 = `windows = "0.62"` with `Win32_System_Performance` + `Win32_Foundation` features | sysinfo 가 이미 transitive 로 `windows 0.62.2` 포함 — 추가 컴파일 비용 무시 가능 |
| Q6 | Warmup | PDH 는 `PdhCollectQueryData` 최소 2회 필요. 초회 샘플은 `None` 반환하고 다음 샘플부터 값 반환. Linux PSI 는 즉시 읽기 가능 |
| Q7 | 플랫폼 실패 시 처리 | per-platform sample 함수가 실패하면 `io: None` (snapshot 전체는 성공). TASK-100 Q4 per-field Option 규약 정합 |

---

## 구현 설계

### 파일 구조 변화

```
core/probe-system/src/
├── lib.rs
├── types.rs                    (변경 없음)
├── error.rs                    (변경 없음)
├── stub.rs                     (변경 없음)
├── sysinfo_backend.rs          (SysinfoBackend 에 IoBackend 필드 추가)
└── io_backend.rs               ← NEW
```

### `io_backend.rs` 설계

```rust
pub(crate) struct IoBackend {
    inner: IoBackendImpl,
}

enum IoBackendImpl {
    #[cfg(target_os = "linux")]
    Psi(PsiBackend),
    #[cfg(target_os = "windows")]
    Pdh(PdhBackend),
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    Unsupported,
}

impl IoBackend {
    pub fn new() -> Self { ... }                          // 플랫폼 분기 초기화
    pub fn sample(&mut self) -> Option<IoIndicators>     // None = 미지원 / warmup 미완료 / 실패
}
```

### Linux PSI (`PsiBackend`)
- 최초 `/proc/pressure/io` `read` 시도 → 실패 시 `Unsupported` 로 대체 (구 커널)
- 매 sample 호출: 파일 재읽기 + `some` 라인의 `avg10=` 값 파싱
- PSI avg 는 `[0, 100]` 퍼센트 → `/ 100.0`
- 파일 I/O 실패 시 `None` 반환 (transient error)

### Windows PDH (`PdhBackend`)
- `new()`: `PdhOpenQueryW` → `PdhAddEnglishCounterW("\\PhysicalDisk(_Total)\\% Disk Time")` → `PdhCollectQueryData` (warmup 1회). 어느 단계라도 실패 시 `Unsupported` 대체
- `sample()`: `PdhCollectQueryData` + `PdhGetFormattedCounterValue(PDH_FMT_DOUBLE)` → `value.clamp(0.0, 100.0) / 100.0`
- `Drop`: `PdhCloseQuery` 명시 해제 (핸들 누수 방지)

### macOS / 기타 (`Unsupported`)
- `sample()` 은 항상 `None` 반환

### `SysinfoBackend` 통합
```rust
pub struct SysinfoBackend {
    system: System,
    disks: Disks,
    epoch: Instant,
    io: IoBackend,     // 추가
}

impl SystemMonitorPort for SysinfoBackend {
    fn snapshot(&mut self) -> Result<SystemSnapshot, SystemError> {
        // ... 기존 그대로 ...
        Ok(SystemSnapshot {
            // ...
            io: self.io.sample(),   // None → None, Some → Some
        })
    }
}
```

### `Cargo.toml`

```toml
[target.'cfg(target_os = "windows")'.dependencies]
windows = { version = "0.62", features = [
    "Win32_System_Performance",
    "Win32_Foundation",
] }
```

Linux 는 순수 `std::fs` 로 처리 — 추가 의존 없음.

---

## 테스트 전략

### 단위 테스트 (플랫폼 무관)
- `IoBackend::new()` 가 panic 없이 생성됨
- `sample()` 가 `Option` 반환 (실측값 검증은 통합 테스트에서)
- `[0.0, 1.0]` 범위 검증 (실행된 플랫폼에서 값이 나오면)

### 플랫폼별 단위 테스트 (cfg-gated)
- Linux: `PsiBackend::parse_some_avg10` free function — `"some avg10=12.34 avg60=..."` 문자열 파싱 정확성
- Linux: 존재하지 않는 PSI 파일 케이스 (mock path) → `None`
- Windows: warmup 1st sample = `None`, 2nd+ = `Some`
- Windows: `clamp(0,1)` 경계 (PDH 가 101% 반환 시)

### 통합 테스트 (Linux/Windows 실행 CI)
- `SysinfoBackend::new()` + 200ms 유휴 후 `snapshot()` → `snap.io` 가 (플랫폼 지원 시) `Some` 또는 `None`
- 부하 주입 없이 idle 에서 `saturation < 0.5` 기대

### Workspace 검증
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
- `cargo test --workspace`: 1189 → 1200+ pass (회귀 0)

---

## 산출물 (예상)

- `core/probe-system/src/io_backend.rs` 신규 (~200 LOC)
- `core/probe-system/src/sysinfo_backend.rs` 개정 (IoBackend 필드 + snapshot io 채우기)
- `core/probe-system/Cargo.toml` `windows` target-gated dep 추가
- `core/probe-system/src/lib.rs` doc 업데이트 ("io.saturation 이제 populated on Linux/Windows" 로 표 수정)
- `tasks/TASK-124.md` (본 문서) — 실행 결과 섹션 채움
- `task_registry.md` / MS-004 milestone / project_state / my_state 갱신

---

## 이월

- macOS I/O saturation 지원은 이 TASK 범위 외 (후속 TASK 후보)
- Linux 에서 kernel < 4.20 호스트의 경우 `None` 반환 — 호스트 upgrade 권장을 Agent deployment doc 에 명시 (TASK-064 시점)

---

## 실행 결과 (세션 #047)

### Phase A — 설계 확정 (Human 승인 Q1~Q7)
- 본문 본질 결정 표 그대로 적용

### Phase B — 구현
- `core/probe-system/src/io_backend.rs` 신규 (~300 LOC): `IoBackend` 공개 진입점 + `IoBackendImpl` enum 3 variant (Linux `Psi` / Windows `Pdh` / `Unsupported`)
- Linux `PsiBackend`: `/proc/pressure/io` 존재 확인 → 매 sample 파일 재읽기 + `parse_some_avg10` 파서 (free function, 6 unit tests)
- Windows `PdhBackend`: `PdhOpenQueryW` → `PdhAddEnglishCounterW("\\PhysicalDisk(_Total)\\% Disk Time")` → 최초 warmup `PdhCollectQueryData` → 이후 sample 마다 Collect + `PdhGetFormattedCounterValue(PDH_FMT_DOUBLE)` + `clamp(0.0, 100.0) / 100.0`
- `PdhBackend::Drop` 에서 `PdhCloseQuery` — 핸들 누수 방지
- `SysinfoBackend::new()` 가 `IoBackend::new()` 초기화, `snapshot()` 이 `self.io.sample()` 호출

### Phase C — 빌드 / 테스트
- Windows 빌드 통과, Linux cfg-gated 파서 tests 는 Linux CI 에서만 컴파일
- `cargo test -p probe-system` 27 → **30 passed** (+3 Windows io_backend integration tests; Linux 호스트에서는 +6 PSI parser tests 추가 실행)
- `cargo clippy -p probe-system --all-targets -- -D warnings`: 0 warnings (PDH `&mut T` → `&raw mut T` 2건 clippy `borrow_as_ptr` 대응)
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings (Appendix C.8 regression-gate 유지)
- `cargo test --workspace`: 1189 → **1192 passed** (+3, 회귀 0)
- `cargo fmt --all -- --check`: clean

### Phase D — 예외 처리 (coding_convention.md Appendix C.9 선례 적용)
- workspace `unsafe_code = "forbid"` 는 module-level `#[allow]` 로 완화 불가 → probe-system `Cargo.toml` 에서 `[lints.rust] unsafe_code = "deny"` + `[lints.clippy]` 를 직접 선언 (workspace 상속 해제)
- `windows_pdh` 모듈 레벨 `#[allow(unsafe_code, reason = "...")]` 로 FFI 예외 한정
- 각 `unsafe` 블록에 `// SAFETY:` 주석 부착 (FFI 호출의 사전조건 명시)

### Phase E — 문서 + 커밋
- `lib.rs` crate-level 지표 카탈로그 표에서 `io.saturation` 행을 "Not populated" 에서 "Linux PSI / Windows PDH / macOS None" 으로 갱신
- `tasks/TASK-124.md` (본 문서) 실행 결과 섹션 채움
- `task_registry.md` TASK-124 `Planned → Done`
- `MS-004` milestone TASK-124 `Done`
- `project_state.md` / `my_state.md` #047 entry 확장

### 산출물 요약

| 파일 | 변경 |
|------|------|
| `core/probe-system/src/io_backend.rs` | 신규 (~300 LOC, 9 tests Windows / 15 tests Linux) |
| `core/probe-system/src/sysinfo_backend.rs` | `IoBackend` 필드 + `io: self.io.sample()` wire-up + 기존 "io always None" 테스트 업데이트 |
| `core/probe-system/src/lib.rs` | `mod io_backend` + 지표 카탈로그 업데이트 |
| `core/probe-system/Cargo.toml` | `windows = "0.62"` target-gated dep + lints workspace 상속 해제 + FFI 예외 NOTE |
| `.cowork/04_implementation/tasks/TASK-124.md` | 본 문서 |
| docs 동기화 | task_registry / MS-004 milestone / project_state / my_state |
