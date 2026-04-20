# TASK-123D: Clippy Drift Cleanup — Phase D (probe-robot)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123D |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass), TASK-123C (Phase C 인사이트) |
| 세션 | session_2026-04-20_004 (#041) |

---

## 의도

`probe-robot` 의 TASK-123B auto-fix 후 잔여 warning 을 수동 트리아지. probe-robot 은 safety / kinematics / motion / health / envelope / mapping / power_envelope / charge_progress 등 모듈이 많고 float 비교 / 수치 cast / 도메인 네이밍이 빈번 → Appendix C 의 `cast_*` SAFETY 주석과 `float_cmp` sentinel/tolerance 분기 패턴이 가장 많이 적용되는 크레이트.

### 범위

- `core/probe-robot/src/` 전체 (kinematics, motion, safety, snapshot, health, envelope, mapping, power_envelope, charge_progress, smoother, astar, traversal, path_follower, odometry, runtime, motor, types, lib, transform)
- test files 포함 (`#[cfg(test)]` 모듈)
- TASK-103 에서 도입된 새 모듈들의 `cast_*` / `similar_names` 처리

### 범위 외

- probe-robot 외 크레이트
- probe-robot 의 API 변경 (공개 타입 rename 등)

---

## 성공 기준 (충족 확인)

- ✅ `cargo clippy -p probe-robot --all-targets` 0 warnings
- ✅ `cargo test --workspace` 회귀 0 (1162 passed / 0 failed / 2 ignored, baseline 동일)
- ✅ 모든 `#[allow]` 에 rationale 주석 존재 (Appendix C.2 의 5원칙 준수)
- ✅ SAFETY 주석 형식 일관성 (cast_*) — Appendix C.3 템플릿

---

## 실행 결과 (세션 #041)

### Baseline Pin

`cargo clippy -p probe-robot --all-targets` → **54 unique warnings** (lib 15 + test 39; test 54에서 lib 13 duplicates 제외).

분류:

| Lint | 건수 | 위치 |
|------|------|------|
| `float_cmp` | 37 | envelope/motion/motor/odometry/path_follower/runtime/safety/types (tests) |
| `cast_possible_truncation` | 3 | types.rs × 2 (`world_to_grid`), odometry.rs × 1 (test) |
| `cast_sign_loss` | 3 | types.rs × 2 (`world_to_grid`), odometry.rs × 1 (test) |
| `cast_precision_loss` (usize → f64) | 2 | types.rs (`grid_to_world`) |
| `cast_precision_loss` (u64 → f64) | 2 | runtime.rs (`battery drain`) |
| `similar_names` | 2 | kinematics.rs (quadsteer FK `vx_f/vy_f/vx_r/vy_r`) |
| `many_single_char_names` | 1 | motor.rs (`compute_single_steer` IK `v, omega, e, a, b, c`) |
| `unused_self` | 1 | motor.rs (`max_steer_angle`) |
| `too_many_lines` | 1 | motion.rs (`shape_with_envelope` 105/100) |
| `missing_errors_doc` | 1 | safety.rs (`set_battery_thresholds`) |
| `items_after_statements` | 1 | transform.rs (`ancestors`) |

### Triage & 적용

| 파일 | lint | 대응 | 이유 |
|------|------|------|------|
| `transform.rs:231` | `items_after_statements` | 실제 fix (const 를 let 위로 이동) | 구조적 개선, trivial |
| `safety.rs:267` | `missing_errors_doc` | 실제 fix (`# Errors` 섹션 추가) | doc 품질 향상 |
| `kinematics.rs:353` | `similar_names` × 2 | `#[allow]` on `fn forward` + RATIONALE | quadsteer FK 도메인 관례 (front/rear axle vx/vy) |
| `motor.rs:287` | `many_single_char_names` | `#[allow]` on `compute_single_steer` + RATIONALE | bicycle-model 닫힌형 IK 의 `A·sin+B·cos=C` 기호 |
| `motor.rs:347` | `unused_self` | `#[allow]` + RATIONALE | 향후 per-robot 기계적 한계 확장을 위한 receiver 유지 |
| `motion.rs:144` | `too_many_lines` | `#[allow]` + RATIONALE | 3축×2모드 pipeline 은 분할 시 sanitize→clamp→ramp→cap 가독성 저하 |
| `runtime.rs:460` | `cast_precision_loss` × 2 | SAFETY + `#[allow]` (local binding) | `delta_ms ≤ 10^4 ms` → f64 mantissa 내 |
| `types.rs:527` | `cast_possible_truncation` + `cast_sign_loss` × 2 | SAFETY + `#[allow]` + `is_finite()` 가드 추가 | grid 크기 ≤ 10^5 cells, `floor + < 0` + `>=width` 2단 가드 |
| `types.rs:542` | `cast_precision_loss` × 2 | SAFETY + `#[allow]` | grid index ≤ 2^52 |
| `odometry.rs:159` | `cast_possible_truncation` + `cast_sign_loss` | SAFETY + `#[allow]` | `FRAC_PI_2 * 1000 ≈ 1570.8` literal |
| 12 test fns | `float_cmp` × 37 | `#[allow]` + RATIONALE | **전량 bit-exact sentinel** (생성자 pass-through / 대수 통과 / 스텝 함수 / 아키텍처 contract) |

### 개별 test 함수 (float_cmp)

| 함수 | 파일 | 비고 |
|------|------|------|
| `min_coerces_nan_inputs_to_zero` | envelope.rs | NaN → `0.0` fail-safe contract |
| `min_speed_dead_zone` | motion.rs | dead-zone snap → `0.0` |
| `scurve_stop_resets_acceleration` | motion.rs | `stop()` → `0.0` |
| `sanitize_accel_cap_behaviour` | motion.rs | 입력 pass-through + clamp sentinel |
| `sanitize_velocity_factor_behaviour` | motion.rs | 입력 pass-through + clamp sentinel |
| `readiness_3stage_default` | motor.rs | 스텝 함수 (`0.0/0.3/0.6/1.0`) |
| `readiness_custom_thresholds` | motor.rs | 스텝 함수 |
| `readiness_blocks_drive_when_misaligned` | motor.rs | 미정렬 → `0.0` |
| `initial_position` | odometry.rs | 생성자 pass-through |
| `reset_position` | odometry.rs | 할당 pass-through |
| `advance_on_arrival` | path_follower.rs | `Waypoint::new(2.0, …)` literal |
| `differential_ignores_lateral` | path_follower.rs | architectural contract: differential → lateral `0.0` |
| `config_builder` | runtime.rs | `with_position` pass-through |
| `speed_limit_none_no_restriction` | safety.rs | `for_grade(None)` pass-through |
| `velocity_command_zero` | types.rs | `VelocityCommand::ZERO` sentinel |

### approx 크레이트 도입 연기 (두 번째 연기)

Phase C (세션 #040) 와 동일 결과: probe-robot 의 37건 `float_cmp` 전부 bit-exact sentinel 로 판명됨. Appendix C.3 상 `#[allow]` + RATIONALE 이 올바른 선택. `approx` 도입은 **첫 non-sentinel 비교 지점 (Phase E~G 중)** 으로 재연기. 패턴의 견고성 확인 — `knowledge_base.md` 인사이트 #5 가 Phase D 에서도 적용됨.

### 변경 규모

`git diff --stat -- core/probe-robot/`:

```
core/probe-robot/src/envelope.rs      |  3 +++
core/probe-robot/src/kinematics.rs    |  4 ++++
core/probe-robot/src/motion.rs        | 18 ++++++++++++++++++
core/probe-robot/src/motor.rs         | 20 ++++++++++++++++++++
core/probe-robot/src/odometry.rs      |  8 ++++++++
core/probe-robot/src/path_follower.rs | 19 ++++++++++++++-----
core/probe-robot/src/runtime.rs       | 11 +++++++++--
core/probe-robot/src/safety.rs        | 16 +++++++++++++---
core/probe-robot/src/transform.rs     |  4 ++--
core/probe-robot/src/types.rs         | 29 +++++++++++++++++++++++++++--
10 files changed, 118 insertions(+), 14 deletions(-)
```

### 검증

- `cargo clippy -p probe-robot --all-targets` → **0 warnings** ✓
- `cargo test --workspace` → **1162 passed / 0 failed / 2 ignored** (baseline 동일) ✓
- `cargo clippy --workspace --all-targets` 잔여: probe-robot 제거 확인, Phase E/F/G 대상 = localization 17 / perception 25 / navigation 40 / runtime 45 / tests 9 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 (총 157)

---

## 리스크 (회고)

- `probe-robot` 의 workspace 내 소비자 (`probe-runtime`, `probe-tests`, plugins) 영향 없음 — `#[allow]` / 내부 변수 renaming / doc 추가만 수행했고 공개 API 시그니처 변경 없음
- `world_to_grid` 에 `is_finite()` 가드를 추가했으나 기존 `gx < 0.0` 가드로 NaN 은 어차피 통과되고 있었음 — 명시적 가드 추가로 정적 분석 근거 강화, 의미적 회귀 없음 (1162 tests pass 로 확인)

---

## 참조

- TASK-123A (Appendix C Lint Triage Matrix)
- TASK-123B (auto-fix 후 잔여 warning 집계)
- TASK-123C (Phase C 수동 triage 인사이트 — float_cmp bit-exact sentinel 패턴)
- `knowledge_base.md` 인사이트 #5 (float_cmp triage 분기 규약)
- session_2026-04-20_004 (실행 세션 로그)
