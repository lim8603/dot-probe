# TASK-123C: Clippy Drift Cleanup — Phase C (probe-device + probe-math)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123C |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | #040 (2026-04-20) |

---

## 의도

`probe-device` (34 warnings, auto-fix 후 잔여 ~5 추정) + `probe-math` (6 warnings, auto-fix 후 잔여 ~3 추정) 에 남은 수동 판단 warning 을 Policy (Appendix C) 기준으로 해결.

### 이 세션에서 처음 사용될 가능성이 있는 항목

- **`approx = "0.5"` 를 workspace `[dev-dependencies]` 로 추가** — `probe-math` 의 float 수학 테스트에서 첫 사용 예상 (`assert_relative_eq!`).

### 범위

- probe-device: BMS/Contactor 관련 `cast_*`, `similar_names`, `must_use_candidate` 등
- probe-math: `similar_names` (수학 관용 표기 — `sinr_cosp` vs `siny_cosp` 은 `#[allow]` + 공식 주석), `many_single_char_names` (쿼터니언 `w, x, y, z` — `#[allow]` + 관용 주석), `float_cmp` in tests → `approx` 전환
- 회귀 테스트 (해당 2 크레이트 단위) + workspace 전체 빌드

### 범위 외

- 다른 크레이트의 warning (Phase D~G)
- `approx` 외 추가 의존성 도입

---

## 성공 기준

- `cargo clippy -p probe-device --all-targets` 0 warnings
- `cargo clippy -p probe-math --all-targets` 0 warnings
- 해당 크레이트 테스트 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재

---

## 참조

- TASK-123A (Appendix C Lint Triage Matrix)

---

## 실행 결과 (2026-04-20, 세션 #040)

### 요약

- `cargo clippy -p probe-device --all-targets` → **0 warnings**
- `cargo clippy -p probe-math --all-targets` → **0 warnings**
- `cargo test --workspace` → **1162 passed / 0 failed / 2 ignored** (baseline 동일, 회귀 0)
- **4 files changed, +63 / -5** (src 파일만)
- 모든 `#[allow]` 에 rationale 주석 부착 (Appendix C.2 2원칙)
- 신규 모듈/크레이트 `#![allow]` 0, 신규 `as` cast 0

### 변경 내역

| 파일 | lint | 대응 |
|------|------|------|
| `core/probe-device/src/types.rs` | 5x `missing_errors_doc` on `LaserScan2D::validate` / `PointCloud3D::validate` / `DepthImage::validate` / `ScanData::validate` / `ImuData::validate_for_capabilities` | `# Errors` 섹션 추가 (Appendix C.3 "실제 fix 권장") — 각 함수의 실제 error variants 를 doc 에 명시 |
| `core/probe-device/src/sensor.rs:617-622` | 2x `float_cmp` on `MountingPosition::ORIGIN.x/yaw == 0.0` | `#[allow(clippy::float_cmp)]` + RATIONALE — ORIGIN 은 literal `0.0` 을 가진 const 이므로 bit-exact 비교가 의도 (Appendix C.3 bit-exact sentinel) |
| `core/probe-math/src/transform.rs:33-38` | 1x `many_single_char_names` on `Quaternion::new(w, x, y, z)` | `#[allow(clippy::many_single_char_names)]` + RATIONALE — Hamilton 쿼터니언 관례 `w, x, y, z` (Appendix C.3) |
| `core/probe-math/src/transform.rs:76-98` | 2x `similar_names` on `sinr_cosp/siny_cosp`, `cosr_cosp/cosy_cosp` | `#[allow(clippy::similar_names)]` + RATIONALE — ZYX Euler sequence 공식의 표준 중간변수 명명 (Appendix C.3) |
| `core/probe-math/src/odometry.rs:253-263` | 3x `float_cmp` on `vx/vy/omega == 0.0` when `dt == 0` | `#[allow(clippy::float_cmp)]` + RATIONALE — `inverse_odometry_exact` 가 `if dt.abs() < DT_EPSILON { return (0.0, 0.0, 0.0) }` 로 literal sentinel 반환 (Appendix C.3 bit-exact sentinel) |

### approx 크레이트 도입 연기 결정

TASK-123C 계획서는 "`approx = "0.5"` workspace `[dev-dependencies]` 첫 도입 예상" 이라 명시했으나, **실제 triage 결과 probe-device + probe-math 의 float_cmp 5건이 모두 bit-exact sentinel 비교** (ORIGIN const reads, zero-dt short-circuit return) 로 확인되었음.

- Appendix C.3 "Float 비교" 매트릭스: **bit-exact 비교는 `#[allow]` + rationale 로 처리**. 이 경우 `approx` 를 도입하면 오히려 "literal 0.0 값이 변질되면 regression" 이라는 의도를 가릴 수 있음.
- 따라서 이번 Phase 에서는 `approx` 를 workspace `[dev-dependencies]` 에 등록하지 않고, **첫 non-sentinel float 비교가 발견되는 Phase (D~G 중)** 으로 도입을 연기.
- 후속 Phase 에서 `.abs() < TOL` 패턴을 `assert_relative_eq!` / `assert_abs_diff_eq!` 로 교체할 가치가 있다고 판단되는 지점이 나오면, 그 시점에 `Cargo.toml` workspace dependency 를 함께 추가한다 (Appendix C.6 규약).

### 성공 기준 체크

- [x] `cargo clippy -p probe-device --all-targets` 0 warnings
- [x] `cargo clippy -p probe-math --all-targets` 0 warnings
- [x] 해당 크레이트 테스트 회귀 0 (probe-device 210+ / probe-math 55, workspace 1162 tests 유지)
- [x] 모든 `#[allow]` 에 rationale 주석 존재 (5개소 — `# RATIONALE:` 또는 동치 주석)

### Phase D~G 입력 잔여 크레이트 (변경 없음)

| Phase | 대상 크레이트 | 잔여 warning (TASK-123B 집계) |
|:-----:|--------------|------------------------------:|
| D | probe-robot | 54 |
| E | probe-localization-reflector + probe-perception-traversal-grid | 17 + 25 = 42 |
| F | probe-navigation-hierarchical-mppi + probe-runtime | 40 + 45 = 85 |
| G | probe-tests + adapter/adapter-sim/vda5050/event/filter | 9 + 21 = 30 |
| **합계** | | **211** (auto-fix 후 총 224 − 이번 Phase C 에서 해결한 13) |

### 인사이트

- **Appendix C.3 "bit-exact sentinel" 규약이 실전에서 유효 검증됨.** 계획서가 "approx 전환" 을 기본값처럼 제시했지만, 실제 코드 triage 시 "literal 반환 sentinel" 이 지배적이면 `#[allow]` 가 올바른 선택. Phase D~G 에서도 각 `float_cmp` 가 production 계산 결과 vs. sentinel 반환 인지 먼저 구분할 것.
- `# Errors` 섹션 작성은 큰 비용이 아니며, 호출자에게 유용한 doc 이므로 `#[allow(clippy::missing_errors_doc)]` 보다 항상 우선 고려.
