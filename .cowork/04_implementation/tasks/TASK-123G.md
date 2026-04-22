# TASK-123G: Clippy Drift Cleanup — Phase G (probe-tests + 나머지 작은 크레이트)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123G |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** (2026-04-22 #045) |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | #045 (2026-04-22) |

---

## 의도

남은 작은 크레이트들의 warning 을 일괄 정리하여 workspace 0 warnings 에 도달.

### 대상 크레이트 (실측 30건)

- `probe-tests` (9 warnings, test-only)
- `probe-adapter-vda5050` (8, test)
- `probe-adapter` (5, test)
- `probe-adapter-sim` (5, test)
- `probe-event` (2, test)
- `probe-filter` (1, test)

### 범위

- 해당 크레이트들의 lib + tests
- 각 크레이트 cargo clippy 0 warnings 확인

### 범위 외

- workspace 전체 재검증 (TASK-123H)

---

## 성공 기준

- 위 크레이트들 개별로 `cargo clippy -p <crate> --all-targets` 0 warnings → **달성**
- 테스트 회귀 0 → **달성** (1162 passed)
- 모든 `#[allow]` 에 rationale 주석 존재 → **달성** (SAFETY/RATIONALE 필수)

---

## 실행 결과 (2026-04-22 #045)

### Baseline (실측)

| 크레이트 | warnings | 주요 lint |
|----------|---------|-----------|
| probe-tests | 9 | float_cmp |
| probe-adapter-vda5050 | 8 | float_cmp |
| probe-adapter | 5 | float_cmp |
| probe-adapter-sim | 5 | float_cmp |
| probe-event | 2 | too_many_lines |
| probe-filter | 1 | cast_precision_loss |
| **합계** | **30** | float_cmp 27 + too_many_lines 2 + cast_precision_loss 1 |

### Post

- 각 크레이트 개별 `cargo clippy -p <crate> --all-targets`: **0 warnings** ✓
- `cargo clippy --workspace --all-targets`: **0 warnings** ✓
- `cargo test --workspace`: **1162 passed / 0 failed / 2 ignored** (baseline 동일)

### Triage 표

| 크레이트 | 파일:라인 | 속하는 fn | 판정 | 조치 |
|----------|-----------|-----------|------|------|
| probe-adapter | state.rs:179-183 | `robot_state_updated_new` | literal pass-through + default-init sentinel | fn-level `#[allow(clippy::float_cmp)]` + RATIONALE |
| probe-tests | adapter_robot.rs:75 | `sim_adapter_pause_resume_cycle` | paused-state snapshot sentinel | fn-level `#[allow]` + RATIONALE |
| probe-tests | vda5050_mapping.rs:34-35 | `task_spec_to_order_json_roundtrip` | literal roundtrip sentinel | fn-level `#[allow]` + RATIONALE |
| probe-tests | vda5050_mapping.rs:104-106 | `state_to_probe_full_conversion` | literal pass-through sentinel | fn-level `#[allow]` + RATIONALE |
| probe-tests | adapter_determinism.rs:140-142 | `sim_adapter_position_determinism` | **determinism sentinel** (approx 부적절) | fn-level `#[allow]` + RATIONALE |
| vda5050 | mapper.rs:238-239 | `task_spec_to_order_navigate` | literal pass-through | fn-level `#[allow]` + RATIONALE |
| vda5050 | mapper.rs:370-372 | `state_to_robot_state` | literal pass-through | fn-level `#[allow]` + RATIONALE |
| vda5050 | mapper.rs:399-400 | `state_without_position` | None-branch default constants | fn-level `#[allow]` + RATIONALE |
| vda5050 | types.rs:350 | `state_serde_roundtrip` | JSON serde lossless | fn-level `#[allow]` + RATIONALE |
| adapter-sim | sim_adapter.rs:363 | `interrupt_pause_resume_via_trait` | paused snapshot | fn-level `#[allow]` + RATIONALE |
| adapter-sim | sim_adapter.rs:401-402 | `config_builder` | `with_position` literal | fn-level `#[allow]` + RATIONALE |
| adapter-sim | sim_robot.rs:310 | `initial_state` | default-init `battery=1.0` | fn-level `#[allow]` + RATIONALE |
| adapter-sim | sim_robot.rs:376 | `pause_and_resume` | paused snapshot | fn-level `#[allow]` + RATIONALE |
| probe-event | event.rs:231 | `all_variants_serde_roundtrip` (112/100) | exhaustive variant enum | fn-level `#[allow(clippy::too_many_lines)]` + RATIONALE |
| probe-event | event.rs:352 | `type_name_matches_serde_tag_for_all_variants` (119/100) | exhaustive variant enum | fn-level `#[allow]` + RATIONALE |
| probe-filter | lwma.rs:368 | `incremental_matches_recomputation_over_many_samples` | `(i+1) as f64`, `i ≤ 5` | fn-level `#[allow(clippy::cast_precision_loss)]` + SAFETY |

### Approx 크레이트 5차 연기 (최종)

Phase G 의 `float_cmp` 27건 전부 bit-exact sentinel (3 패턴 — literal pass-through / paused snapshot / determinism 비교) 로 판명.

**시리즈 누적 (C+D+E+F+G = 74건 float_cmp) 중 approx 후보 0건.**

특히 `adapter_determinism.rs` 의 `sim_adapter_position_determinism` 은 **determinism test** 로, tolerance 비교를 사용하면 determinism 회귀를 감출 수 있으므로 strict equality 가 의도된 invariant 임. Approx 도입 부적절.

**결론**: `approx` 크레이트 도입은 TASK-123H 이후 실제 계산 코드 (production path) 에서 tolerance 비교가 처음 등장할 때로 최종 이월. 현재까지의 전 코드베이스에서 `float_cmp` 는 전부 의도된 bit-exact sentinel 이며, `#[allow]` + RATIONALE 이 올바른 조치임.

### 변경 파일

| 파일 | 변경 |
|------|------|
| `core/probe-adapter/src/state.rs` | `robot_state_updated_new` test fn `#[allow(clippy::float_cmp)]` + RATIONALE |
| `core/probe-tests/src/adapter_robot.rs` | `sim_adapter_pause_resume_cycle` test fn `#[allow]` + RATIONALE |
| `core/probe-tests/src/vda5050_mapping.rs` | 2 test fn `#[allow]` + RATIONALE |
| `core/probe-tests/src/adapter_determinism.rs` | `sim_adapter_position_determinism` test fn `#[allow]` + RATIONALE (determinism sentinel) |
| `plugins/adapters/probe-adapter-vda5050/src/mapper.rs` | 3 test fn `#[allow]` + RATIONALE |
| `plugins/adapters/probe-adapter-vda5050/src/types.rs` | `state_serde_roundtrip` test fn `#[allow]` + RATIONALE |
| `plugins/adapters/probe-adapter-sim/src/sim_adapter.rs` | 2 test fn `#[allow]` + RATIONALE |
| `plugins/adapters/probe-adapter-sim/src/sim_robot.rs` | 2 test fn `#[allow]` + RATIONALE |
| `core/probe-event/src/event.rs` | 2 test fn `#[allow(clippy::too_many_lines)]` + RATIONALE |
| `core/probe-filter/src/scalar/lwma.rs` | 1 test fn `#[allow(clippy::cast_precision_loss)]` + SAFETY |

전체: **10 files +77/-0**.

---

## 참조

- TASK-123A (Appendix C — Clippy Policy)
- TASK-123B (auto-fix 후 잔여 집계)
- TASK-123C (device + math) — float_cmp 5건 sentinel
- TASK-123D (robot) — float_cmp 37건 sentinel
- TASK-123E (localization + perception) — float_cmp 0건
- TASK-123F (navigation + runtime) — float_cmp 4건 sentinel
- **knowledge_base.md 인사이트 #5 5번째 분기** — approx 5차 연기 (최종 결정 지점)
- **다음**: TASK-123H (최종 검증 + CI `-D warnings` gate 수립)
