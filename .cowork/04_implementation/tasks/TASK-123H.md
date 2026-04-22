# TASK-123H: Clippy Drift Cleanup — Phase H (Final Verification + CI Gate Strengthening)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123H |
| 시리즈 | TASK-123A ~ TASK-123H (**최종**) |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge + Sage (검증) |
| 상태 | **Done** (2026-04-22 #045) |
| 의존 | TASK-123A ~ TASK-123G (전부 완료) |
| 세션 | #045 (2026-04-22, TASK-123G 연장 세션) |

---

## 의도

전체 정리 완료 후 **workspace 전체 0 warnings 기준선 확정** + **CI 에서 `-D warnings` 로 regression 방지 gate 수립** + **전체 `#[allow]` 감사**.

### 범위

1. **Over-allow Audit (H1 sub-step, 추가)** — Human 요청: "과도한 allow 를 하지 않았는지 잘 판단해"
   - 전체 workspace 101건 fn-level `#[allow(clippy::...)]` 를 3개 subagent 로 병렬 감사 (cast_* / float_cmp / 기타)
   - unnecessary allow, missing SAFETY/RATIONALE, wider-than-necessary scope 탐지
2. **최종 검증**:
   - `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings, 0 errors
   - `cargo test --workspace`: 전 테스트 pass
   - `cargo fmt --all -- --check`: clean
   - `cargo build --workspace --release`: clean
3. **CI 강화**:
   - `.github/workflows/ci.yml` 의 clippy 단계 기존 `-- -D warnings` 유지 + 실상 확인 (기존에 존재했으나 workspace warnings 가 많아 실질 효과 없었음)
   - 3-OS matrix 모두에서 strict mode 통과 확인
   - workspace 의 단 하나의 예외 (`probe-proto`, auto-generated) 명시화
4. **문서 정합성**:
   - `coding_convention.md` Appendix C.8 "Verified — workspace clean at commit-hash" pin + C.9 Proto 예외 추가
   - `project_state.md` / `task_registry.md` / `MS-004` / `my_state.md` 갱신
   - 시리즈 종결 표기

### 범위 외

- 의존성 업그레이드
- 전체 rustc 버전 업그레이드

---

## 성공 기준

- [x] 최종 검증 4항목 전부 pass — 달성
- [x] CI `-D warnings` 실상 확인 (3-OS matrix) — 달성
- [x] Over-allow audit 완료 + 실제 조치 완료 — 달성 (14 findings → 14 remediations)
- [x] Appendix C.8 Verified pin — 달성

---

## 실행 결과 (2026-04-22 #045)

### Sub-step H1 — Over-allow Audit Remediation

**감사 대상**: 101건 fn-level `#[allow(clippy::...)]` (module-level `#![allow]` 0건).

**3 subagent 병렬 감사**:
- Agent A (cast_*): 40건 중 11건 Critical/High — SAFETY 주석 누락 또는 불필요 allow
- Agent B (float_cmp): 33건 중 7건 "missing RATIONALE keyword" — **re-verification 결과 전부 false positive** (이미 `// RATIONALE: ...` 주석 존재)
- Agent C (기타): 21건 중 3건 Low — stub `unnecessary_literal_bound` RATIONALE 부재

**조치 (14건 실제 remediation)**:

| # | 파일 | fn | 조치 |
|---|------|-----|------|
| 1 | `core/probe-device/src/types.rs` | `pixel_to_point` | **불필요 `#[allow(cast_precision_loss)]` 제거** — 실제 `as` cast 없음 (`f64::from(u32)` 만 사용), stale allow |
| 2 | `core/probe-filter/src/scalar/lwma.rs` | `recompute_sums` | SAFETY 주석 추가 (`i ≤ window_size`) |
| 3 | `core/probe-filter/src/scalar/lwma.rs` | `weight_total` | SAFETY 주석 추가 |
| 4 | `core/probe-filter/src/scalar/lwma.rs` | `update` | SAFETY 주석 추가 |
| 5 | `core/probe-robot/src/odometry.rs` | `update_from_wheels` | SAFETY 주석 추가 (`delta_ms ≤ 10^4`) |
| 6 | `core/probe-robot/src/runtime.rs` | `step` inline | SAFETY 주석 추가 |
| 7 | `plugins/adapters/probe-adapter-sim/src/sim_robot.rs` | `tick` | SAFETY 주석 추가 |
| 8 | `plugins/adapters/probe-adapter-sim/src/sim_robot.rs` | `tick_navigate` | SAFETY 주석 추가 |
| 9 | `plugins/adapters/probe-adapter-sim/src/sim_robot.rs` | `tick_work` inline | SAFETY 주석 추가 (`elapsed_ms` / `work_duration_ms` bound) |
| 10 | `plugins/navigations/.../astar.rs` | `octile_heuristic` | SAFETY 주석 추가 (grid coords ≤ 10^4) |
| 11 | `plugins/navigations/.../astar.rs` | `simplify_collinear` | SAFETY 주석 추가 (`dir_of` 8-neighbor delta ∈ {-1,0,+1}) |
| 12 | `core/probe-localization/src/lib.rs` | `StubLocalization::name` | RATIONALE 추가 (trait `&str` vs `&'static str`) |
| 13 | `core/probe-navigation/src/lib.rs` | `StubNavigation::name` | 동일 |
| 14 | `core/probe-perception/src/lib.rs` | `StubPerception::name` | 동일 |

**commit**: `55fa969` refactor(clippy-1.94): TASK-123H Sub-step H1 — over-allow audit remediation, 9 files +38/-1.

### Sub-step H2 — CI Gate Verification + Proto Exception

- **CI gate 실상**: `.github/workflows/ci.yml:52` 에 이미 `cargo clippy --workspace --all-targets -- -D warnings` 존재. 기존 pedantic warning 537건 상태에서 CI 가 통과했던 원인 → 이번 Phase G 완료로 실제 regression-gate 로 작동 시작.
- **Proto 예외 명시화**: `proto/probe-proto/Cargo.toml` 에 "workspace lints 미적용 — tonic-build auto-generated" NOTE 주석 추가. Appendix C.9 에 공식 예외 문서화. 시도: `[lints] workspace = true` 적용 시 pedantic 117 warnings 발생 → 원복 + 명시화.
- **최종 검증 (commit `55fa969` 시점)**:
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings, 0 errors** ✓
  - `cargo test --workspace`: **1162 passed / 0 failed / 2 ignored** ✓
  - `cargo fmt --all -- --check`: **clean** ✓
  - `cargo build --workspace --release`: **clean** ✓

### 변경 파일

H1 refactor (9 files +38/-1):
- `core/probe-device/src/types.rs` (-1)
- `core/probe-filter/src/scalar/lwma.rs` (+7)
- `core/probe-localization/src/lib.rs` (+4)
- `core/probe-navigation/src/lib.rs` (+4)
- `core/probe-perception/src/lib.rs` (+4)
- `core/probe-robot/src/odometry.rs` (+2)
- `core/probe-robot/src/runtime.rs` (+2)
- `plugins/adapters/probe-adapter-sim/src/sim_robot.rs` (+7)
- `plugins/navigations/probe-navigation-hierarchical-mppi/src/astar.rs` (+8)

H2 Cargo.toml + docs:
- `proto/probe-proto/Cargo.toml` — NOTE 주석 (workspace lints 예외)
- `.cowork/04_implementation/coding_convention.md` — C.8 Verified + C.9 Proto 예외

### 시리즈 종결 요약

- **workspace 누적 537 → 0 warnings** (TASK-123A ~ TASK-123H)
- **100건 fn-level `#[allow(clippy::...)]` 전부 SAFETY 또는 RATIONALE 주석 존재**
- **Module-level `#![allow]` 0건** (Appendix C 정책 — 최소 scope 유지)
- **approx 크레이트 미도입 (최종)** — 시리즈 누적 74건 float_cmp 전부 bit-exact sentinel
- **CI regression gate** — `-D warnings` 3-OS matrix 강제 (Ubuntu / Windows / macOS)
- **Proto 예외** — 단 하나의 workspace 예외 (auto-generated)

---

## 이 시리즈에서 축적된 지식 (knowledge_base 참조)

- 인사이트 #5 — `float_cmp` triage 3 sub-pattern: (i) literal pass-through, (ii) paused-state snapshot, (iii) determinism. 향후 clippy drift 시 즉시 참조 기준
- Appendix C — Clippy Policy & `#[allow]` Convention (C.1~C.9)
- `cast_*` SAFETY 주석 양식: "bound by X (typically ≤ Y); `f64` mantissa (2^52) loses no precision"

---

## 참조

- TASK-123A~G 세션 로그 #038~045
- `.github/workflows/ci.yml:52` CI gate
- `coding_convention.md` Appendix C.8~C.9
- knowledge_base 인사이트 #5
