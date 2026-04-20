# TASK-123F: Clippy Drift Cleanup — Phase F (probe-navigation-hierarchical-mppi + probe-runtime)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123F |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | #044 (2026-04-20) |

---

## 의도

2번째 큰 크레이트 쌍 정리.

- `plugins/navigations/probe-navigation-hierarchical-mppi` (실측 34 warnings — lib 33 + test extras)
- `core/probe-runtime` (실측 45 warnings — lib 43 + test extras)

### 범위

- 해당 2 크레이트의 lib + tests

### 범위 외

- MPPI 알고리즘 변경, runtime 스레드 구조 변경

---

## 성공 기준

- `cargo clippy -p probe-navigation-hierarchical-mppi --all-targets` 0 warnings ✅
- `cargo clippy -p probe-runtime --all-targets` 0 warnings ✅
- 테스트 회귀 0 — 1162 passed / 0 failed / 2 ignored ✅
- 모든 `#[allow]` 에 RATIONALE/SAFETY 주석 존재 ✅

---

## 실행 결과

### 범위 & baseline

| 크레이트 | baseline | post | 처리 |
|----------|----------|------|------|
| probe-navigation-hierarchical-mppi | 34 | 0 | astar.rs / mppi.rs / node_link.rs / smoother.rs |
| probe-runtime | 45 | 0 | async_bridge.rs / control_thread.rs / process.rs / safety_thread.rs / thread.rs |
| **합계** | **79** | **0** | **9 files +162/-19** |

Workspace 잔여: **114 → 30** (= tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1 → TASK-123G 범위).

### Triage 표 (Appendix C.3 적용)

#### probe-navigation-hierarchical-mppi (34 → 0)

| Lint | 건수 | 패턴 | 적용 |
|------|------|------|------|
| `cast_*` (possible_truncation / possible_wrap / sign_loss / precision_loss) | 17 | A* 좌표 wrap (usize↔i32 bounds guard) + usize→u8 direction idx (NEIGHBORS 8개) + `usize as f64` cost normalization (`traj.len()-1` ≤ time_steps ~100) + `.ceil() as usize` arc steps (bounded) | fn-level `#[allow]` + SAFETY/RATIONALE |
| `similar_names` | 3 | A* `search` (sx/sy/gx/gy/nx/ny 좌표), `planned_path_feeds_into_waypoint_planner` test (planner/planned), `astar_output_to_smooth_to_planner` test (planner/smoother/planned/smoothed) | fn-level `#[allow]` + RATIONALE |
| `float_cmp` | 4 | same-cell short-circuit 반환값 (`0.0` sentinel), MPPI determinism test (bit-exact 같은 시드), GoalCost 먼-거리 early-return sentinel | fn-level `#[allow]` + RATIONALE |
| `manual_let_else` | 4 | node_link.rs 3건 + mppi.rs 1건 — `match Option { Some => .., None => return }` 패턴 | **실제 fix (let-else 변환)** |

#### probe-runtime (45 → 0)

| Lint | 건수 | 패턴 | 적용 |
|------|------|------|------|
| `needless_pass_by_value` | 20 | thread body fn (spawn / control_loop / localization_loop / navigation_loop / perception_loop / safety_loop) — 모든 by-value arg 는 thread closure 로 move 되는 소유 자원 (channel endpoint, Arc, ShutdownSignal, Heartbeat, SharedState) | fn-level `#[allow]` + RATIONALE |
| `cast_possible_truncation` | 4 | `Duration::as_millis() as u64` × 3 (epoch elapsed, ~584M-year overflow) + `control_loop` clamped delta_ms (config.interval_ms\*2 ≤ u32) | fn-level `#[allow]` + SAFETY |
| `missing_panics_doc` | 11 | Mutex poisoning panics (SafetyInputs battery/contactor × 4, SharedHealthState envelope/demand × 4), thread spawn `.expect` (SafetyThreadHandle::spawn + RobotProcess::spawn), TickTimer::from_ms assert | **# Panics 섹션 추가** |
| `missing_errors_doc` | 4 | ControlThreadHandle::join + SafetyThreadHandle::join + RobotProcess::send_command + RobotProcess::shutdown | **# Errors 섹션 추가** |
| `used_underscore_binding` | 2 | async_bridge.rs test `_sync_cmd_tx` 가 실제 spawn arg 로 사용됨 | **rename (`_sync_cmd_tx` → `sync_cmd_tx`)** |

### Phase F 특이점

1. **실제 fix 4건 (manual_let_else)** — node_link.rs `compute_transition` 에서 3개 연속 match→let-else, mppi.rs `MppiNavigator::update` goal 언래핑. TASK-123B auto-fix 에서 semantic-touching 변환은 이미 적용되었으나 `return with side effects` (추가 statement 포함) 케이스는 수동 변환 필요.
2. **실제 fix 2건 (used_underscore_binding)** — async_bridge.rs 테스트에서 `_sync_cmd_tx` 바인딩은 스폰 arg 로 실제 사용됨. 관례상 underscore prefix 는 "의도적 미사용" 인데 여기선 일관성 위배. rename 이 표준 답.
3. **`approx` 크레이트 4차 연기** — Phase F 의 `float_cmp` 4건 전부 bit-exact sentinel (same-cell `0.0`, determinism bit-exact seed match, early-return `0.0`) 로 판명. knowledge_base 인사이트 #5 의 4번째 분기 추가 기록. 실제로 이제 시리즈 전체 (C+D+E+F = 47건) 에서 `approx` 도입 후보는 0건. Phase G (tests + 작은 크레이트) 가 마지막 기회.
4. **`needless_pass_by_value` 20건 일괄 처리** — `thread::spawn` 을 쓰는 모든 worker 함수가 패턴 대상. 코멘트는 fn 마다 1~2줄로 공통 RATIONALE ("thread body — owns X for its lifetime") 유지.
5. **# Panics/# Errors 섹션 15건 추가** — doc quality 개선 (실질적인 산출물). 특히 mutex poisoning panic 은 safety subsystem 의 fail-fast 시그널로 명시.

### 검증

```bash
cargo clippy -p probe-navigation-hierarchical-mppi --all-targets --no-deps  # 0 warnings
cargo clippy -p probe-runtime --all-targets --no-deps                        # 0 warnings
cargo clippy --workspace --all-targets                                        # 잔여 30 (TASK-123G 범위)
cargo test --workspace                                                        # 1162 passed / 0 failed / 2 ignored
```

---

## 리스크 (회고)

- **(해소됨)** MPPI `similar_names` 예상치 → 실제는 `search` fn 하나로 수렴 (이미 `#[allow]` 있던 지점). 통합 테스트 쪽 2건만 추가. 모듈 레벨 `#![allow]` 유혹은 현실화되지 않음.
- **(해소됨)** runtime `format_args inline` → 이번 Phase 에서 발견되지 않음 (Phase B auto-fix 에서 이미 처리).
- **(새로 발견)** `needless_pass_by_value` 가 thread body 패턴에 대량 집중 — fn-level `#[allow]` 반복이 되었으나 Policy 에 따라 최소 단위 유지 (모듈 레벨 silence 회피).

---

## 참조

- TASK-123A (Appendix C)
- 세션 #044 (2026-04-20) 세션 로그
- knowledge_base 인사이트 #5 — float_cmp bit-exact vs. tolerance (4차 validation)
