# TASK-123: Clippy Drift Cleanup (§A – §H)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 |
| 관련 Milestone | MS-004 |
| 담당 | Forge + Sage |
| 상태 | Done |

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §A | Clippy Drift Cleanup — Phase A (Policy & Convention) | Done (#038) |
| §B | Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass) | Done (#039) |
| §C | Clippy Drift Cleanup — Phase C (probe-device + probe-math) | Done (#040) |
| §D | Clippy Drift Cleanup — Phase D (probe-robot) | Done (#041) |
| §E | Clippy Drift Cleanup — Phase E (probe-localization-reflector + probe-perception-traversal-grid) | Done (#043) |
| §F | Clippy Drift Cleanup — Phase F (probe-navigation-hierarchical-mppi + probe-runtime) | Done (#044) |
| §G | Clippy Drift Cleanup — Phase G (probe-tests + 나머지 작은 크레이트) | Done (#045) |
| §H | Clippy Drift Cleanup — Phase H (Final Verification + CI Gate Strengthening) | Done |

---

## §A — Clippy Drift Cleanup — Phase A (Policy & Convention) (옛 번호 `TASK-123A`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §A |
| 시리즈 | **TASK-123 §A–H** (Workspace Pedantic Drift 전량 정리, clippy 1.94.1) |
| 관련 Milestone | MS-004 (Infra/Quality) — 활성 milestone 귀속, 실제 영향 범위는 workspace 전체 |
| 관련 Intent | 전 Intent (workspace 품질 기준선) |
| 담당 | Forge |
| 상태 | In Progress (2026-04-20 #038) |
| 의존 | 없음 (Phase A 는 policy 작성 only) |
| 시작일 | 2026-04-20 |
| 세션 | #038 |

---

### 의도

Workspace 전역에 누적된 **약 400건의 pedantic warnings** (14 크레이트, `clippy::pedantic = "warn"` 설정 이래 TASK-001 부터 누적) 를 정식으로 정리하기 위한 시리즈의 **첫 단계 — Policy & Convention 확정**.

- Phase A 의 역할은 **일관된 판단 근거 문서화** — 크레이트별 세션 (Phase C~G) 에서 `#[allow]` 판단이 드리프트하지 않도록 선행 고정.
- 실제 코드 수정은 Phase B 부터.

#### 범위 (Phase A)

1. `coding_convention.md` 에 **Appendix C (Clippy Policy & Allow Convention + Lint Triage Matrix)** 작성
2. TASK-123 시리즈 (A~H) registry 등록 + MS-004 milestone 반영
3. Phase B~H 각각의 scope/의존/성공기준 초안

#### 범위 외 (Phase A 에서 하지 않음)

- 실제 코드 수정 (Phase B~G)
- `approx` crate 실제 dev-dep 추가 (Phase C 에서 첫 사용시 동시 도입)
- CI 의 `-D warnings` 강화 (Phase H — 모든 warning 0 된 후에 최종 gate 로서 도입)

---

### 본질 결정 (시리즈 공통, Human 승인 세션 #038)

#### Scope

- **A. 전량 정리** (전체 ~400 pedantic warnings, tests 포함).
- 비판적 검토 시점에 B/C/D 대안 존재했으나 Human 은 "품질 기준선을 제대로 세우는" 방향 (A) 선택.

#### Q1 — 세션 분할 전략: Hybrid

```
Phase A  Policy & Convention                                   ← 이 문서
Phase B  Workspace auto-fix pass (cargo clippy --fix)
Phase C  probe-device (34) + probe-math (6)
Phase D  probe-robot (95) — 최대
Phase E  probe-localization-reflector (22) + probe-perception-traversal-grid (29)
Phase F  probe-navigation-hierarchical-mppi (90) + probe-runtime (79)
Phase G  probe-tests (31) + 나머지 (vda5050/sim/event/filter/profile/adapter 합산 ~32)
Phase H  최종 검증 — cargo clippy --workspace --all-targets 0 warnings 확정 + CI -D warnings 강화
```

**Hybrid 채택 이유** (순수 per-crate 대비 개선점):
- cross-cutting lint (예: `cast_possible_truncation` 34건이 14 크레이트 산재) 의 일관성 유지
- auto-fix 가능분 ~250건을 Phase B 에서 일괄 처리 → 리듬 분리
- Policy (Phase A) 선행 → 크레이트별 세션 판단 기준 통일

#### Q2 — ADR 등록 여부: 불필요

- 이 결정은 **task 실행 전략** 이지 architecture 결정이 아님.
- 단, 재사용 가능한 규약은 `coding_convention.md` Appendix C 로 승격 → 향후 다른 clippy drift 이벤트 (예: 1.95, 1.96) 에서도 참조.

#### Q3 — `#[allow]` 선언 위치: 최소 단위

- 함수 / 변수 / expression attribute 수준 (`#[allow(clippy::cast_possible_truncation)]` 을 해당 statement 위에).
- 모듈 단위 `#![allow]` 는 **명시적으로 그 모듈 전체가 해당 lint 의 성격과 맞을 때만** (예: FFI 바인딩 모듈의 `cast_sign_loss`).
- 크레이트 단위 `#![allow]` 는 금지 (기본적으로 prohibition level).

#### Q4 — `#[allow]` rationale 주석: 필수

- 모든 `#[allow(...)]` 에 **한 줄 이상 주석** (직전 줄 또는 attribute 우측 inline):
  ```rust
  // SAFETY: grid index bounded by width*height (<= usize::MAX/4), truncation impossible
  #[allow(clippy::cast_possible_truncation)]
  let idx = (y * width + x) as usize;
  ```
- future reader 가 "이 allow 가 의도적인지 실수인지" 알 수 있게.
- Reviewer 는 rationale 누락 시 PR reject.

#### Q5 — `float_cmp` in tests: `approx` crate 도입

- **Production 코드**: `(a - b).abs() < EPS` (inline epsilon) + 필요시 `ApproxEq` 도메인 함수 정의.
- **Test 코드**: `approx::assert_relative_eq!` / `assert_abs_diff_eq!` 사용.
- `approx = "0.5"` 는 workspace `[dev-dependencies]` 로 등록 (Phase C 의 첫 사용 시점에 실제 추가).
- `#[allow(clippy::float_cmp)]` 은 **"의도적 bit-exact 비교" 만** (예: enum discriminant 로 사용되는 float 상수, 0.0 / 1.0 확정값).

#### Q6 — `cast_*` in domain code: `#[allow]` + SAFETY 스타일 주석

- 대상: `cast_possible_truncation` / `cast_sign_loss` / `cast_precision_loss` / `cast_lossless` / `cast_possible_wrap`
- 시뮬레이션 domain 특성 상 `f64 → i32 / usize` (grid index, timestamp), `i64 → u64` (monotonic counter) 등이 **의도적**.
- `.try_into()` + `.expect()` 는 hot path 에 분기 오버헤드 + panic 경로 추가 → 오히려 손해 (시뮬 성능 요건).
- 대안: `// SAFETY: <경계조건>` 형식 주석 + `#[allow]`.
- 단, **경계조건이 증명되지 않은 cast** 는 `#[allow]` 금지 → 실제 bound check 또는 `.try_into()` 로 해결.

#### Q7 — Tests 포함 여부: 포함

- `cargo clippy --all-targets` 기준 0 warnings.
- "workspace clippy 0 warnings" 를 신뢰할 수 있는 재진입 기준선으로 삼으려면 tests 도 clean 해야 함.
- test 전용 허용 패턴은 Appendix C 에 정리 (예: `assert_eq!` 의 `float_cmp` 는 `assert_relative_eq!` 로 일괄 전환).

---

### 산출물 (Phase A)

| # | 산출물 | 파일 | 상태 |
|---|--------|------|------|
| 1 | Appendix C 섹션 (Clippy Policy + Allow Convention + Lint Triage Matrix) | `.cowork/04_implementation/coding_convention.md` | 작성 |
| 2 | TASK-123.md (이 문서) | `.cowork/04_implementation/tasks/TASK-123.md` | 작성 |
| 3 | TASK-123 §B–H.md stub | `.cowork/04_implementation/tasks/TASK-123{B..H}.md` | 작성 |
| 4 | task_registry.md Infra/Quality 서브섹션 + 8 rows | `.cowork/04_implementation/task_registry.md` | 갱신 |
| 5 | MS-004 milestone 에 Infra/Quality 섹션 추가 | `.cowork/04_implementation/milestones/MS-004_Robot_Control_Enrichment.md` | 갱신 |

---

### 성공 기준 (Phase A)

- Appendix C 가 coding_convention.md 에 반영됨
- TASK-123 §B–H 가 registry 에 올라가 다음 세션에서 즉시 착수 가능
- Phase B 가 참조할 "auto-fix 실행 프로세스 + 회귀 검증 체크리스트" 가 TASK-123.md 에 요약됨

---

### 다음 단계

- **Phase B (TASK-123 §B)**: Workspace auto-fix pass (`cargo clippy --fix --workspace --allow-dirty --all-targets`), 회귀 테스트 (1162 tests 유지), 남은 warning 재집계
- Phase C 부터는 Appendix C 기준으로 수동 판단

---

## §B — Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass) (옛 번호 `TASK-123B`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §B |
| 시리즈 | TASK-123 §A–H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | **TASK-123 §A** (Policy 확정) |
| 세션 | #039 (2026-04-20) |
| 커밋 | `c3b3a42` (refactor) + docs sync commit (세션 #039) |

---

### 의도

`cargo clippy --fix --workspace --allow-dirty --all-targets` 를 안전하게 일괄 실행하여 auto-fix 가능한 ~250건의 pedantic warning 을 선행 처리. Phase C~G 에서는 수동 판단 필요한 warning 만 남겨 리뷰 집중도를 높임.

#### 범위

- workspace 전체 auto-fix 실행 (실험적 보수/회귀 방지 포함)
- 회귀 검증: `cargo test --workspace` (1162 tests 유지)
- `cargo clippy --workspace --all-targets 2>&1` 재집계 → 크레이트별 남은 warning 수 기록
- TASK-123 §A 의 Appendix C 와 대조하여, auto-fix 결과가 policy 에 위배되는 항목이 있으면 rollback 후 별도 세션에서 수동 처리 (예: `doc_markdown` 은 auto-fix 로도 안전하지만, `manual_let_else` 같은 구조 변경은 신중)
- Commit 2건 분리: (1) `refactor(clippy-1.94): workspace auto-fix pass` + (2) `docs(cowork): TASK-123 §B complete — N warnings → M`

#### 범위 외

- `#[allow]` 추가 (Phase C~G)
- 수동 리팩터링 (Phase C~G)
- CI 설정 변경 (Phase H)

---

### 실행 프로세스 (체크리스트)

1. baseline pin: `cargo clippy --workspace --all-targets > baseline_before.txt`
2. baseline 테스트: `cargo test --workspace` → 1162 passed 확인
3. auto-fix 실행: `cargo clippy --fix --workspace --allow-dirty --all-targets`
4. fmt: `cargo fmt --all`
5. post pin: `cargo clippy --workspace --all-targets > baseline_after.txt`
6. 회귀 테스트: `cargo test --workspace` → **여전히 1162 passed** 확인
7. diff 리뷰: `git diff --stat` + 의심 파일 개별 확인
8. Policy 위배 점검: Appendix C triage matrix 대조 (auto-fix 결과가 의도와 다르면 rollback 후 메모)
9. 커밋 2건 분리
10. 남은 warning 크레이트별 수치 기록 → Phase C 착수 시 참조

---

### 성공 기준

- `cargo test --workspace` 회귀 0 (1162 tests 유지)
- `cargo clippy --workspace --all-targets` warning count 이 baseline 대비 최소 200 이상 감소
- Policy 위배 변경 0 (또는 rollback 완료)
- 남은 warning 크레이트별 집계표 세션 로그 / my_state 에 기록

---

### 리스크

- auto-fix 가 semantic 변경을 일으킬 가능성 — `manual_let_else`, `single_match_else` 등은 의도적으로 보수적으로 처리 필요. `--fix` 가 변환한 결과가 원본과 등가인지 git diff 로 반드시 개별 확인.
- `doc_markdown` 의 백틱 추가가 doc 내부에 의도한 plain text (예: 사람 이름, URL) 를 망가뜨릴 수 있음 — diff 확인.

---

### 참조

- TASK-123 §A: Policy & Convention (Appendix C)
- `coding_convention.md` Appendix C (Lint Triage Matrix)

---

### 실행 결과 (2026-04-20, 세션 #039)

#### 요약

- `cargo clippy --fix --workspace --allow-dirty --all-targets` 일괄 적용 + `cargo fmt --all`
- **39 files changed, +374 / -384** (commit `c3b3a42`)
- 회귀 테스트: **1162 passed / 0 failed / 2 ignored** (baseline 동일)
- Warning count: **537 → 247 (-290, -54%)** — 성공기준 ≥200 감소 충족
- `#[allow]` 신규 추가 0, `#![allow]` 신규 추가 0, 신규 `as` cast 0 — **Appendix C.2 5원칙 무위배**
- Baseline 실측치가 TASK-123 §A 추정 ~400 보다 137건 많음 (537). 대부분이 단일 크레이트 (`probe-robot` 169 / `probe-navigation-hierarchical-mppi` 103 / `probe-runtime` 82) 에 집중됨이 확인

#### 변경 lint 카테고리 (Appendix C.3 "실제 fix" 분류)

| 카테고리 | 변환 예 |
|----------|---------|
| 도큐멘트 | `doc_markdown` — `DoubleSteer` → `\`DoubleSteer\`` |
| 포맷 | `uninlined_format_args` — `"{}, {}", a, b` → `"{a}, {b}"` |
| 수치 cast | `cast_lossless` — `x as f64` → `f64::from(x)` |
| 제어흐름 | `single_match_else` — `match X { A => .., _ => .. }` → `if let A = X { .. } else { .. }` |
| 수학 관용구 | `manual_midpoint` — `(a + b) / 2.0` → `f64::midpoint(a, b)` |
| Range | `range_plus_one` — `..t+1` → `..=t` |
| Iter | `cloned_instead_of_copied`, `needless_iter`, `needless_range_loop` |
| Bool 변환 | `bool_to_int_with_if` — `if b { 1 } else { 0 }` → `usize::from(b)` |
| API 표면 | `#[must_use]` 추가 (builder/query 함수) |
| Lifetime | trait impl `&str` → `&'static str` (trait contract 는 `&str` 유지, subtyping 안전) |

#### 크레이트별 잔여 warning (Phase C~G 입력)

| Crate | Before | After | Δ | Phase |
|-------|-------:|------:|---:|:-----:|
| probe-robot | 169 | 54 | -115 | **D** |
| probe-navigation-hierarchical-mppi | 103 | 40 | -63 | **F** |
| probe-runtime | 82 | 45 | -37 | **F** |
| probe-device | 36 | 7 | -29 | **C** |
| probe-tests | 31 | 9 | -22 | **G** |
| probe-perception-traversal-grid | 29 | 25 | -4 | **E** |
| probe-localization-reflector | 28 | 17 | -11 | **E** |
| probe-math | 9 | 6 | -3 | **C** |
| probe-adapter-vda5050 | 8 | 8 | 0 | **G** |
| probe-adapter | 6 | 5 | -1 | **G** |
| probe-adapter-sim | 5 | 5 | 0 | **G** |
| probe-event | 2 | 2 | 0 | **G** |
| probe-profile | 2 | 0 | -2 | **—** (clean) |
| probe-filter | 1 | 1 | 0 | **G** |
| **합계** | **511** | **224** | **-287** | |

> 참고: `^warning:` 전체 라인 기준은 BEFORE 537 / AFTER 247 — `generated N warnings` 크레이트 합계 (511/224) 와 차이는 일부 sub-target (doc-test 등) 에서 이중 계상된 것으로 추정. Phase C~G 트리아지는 "generated N" 집계를 기준으로 한다.

#### 리스크 / 특이사항

- `match X { A => .., _ => debug_assert!(false); ZERO }` 형태 다수 fall-back 이 `if let A = X { .. } else { .. }` 로 변환됨. semantic 등가 + 테스트 통과 확인 (kinematics.rs `DifferentialFK/SingleSteerFK/DoubleSteerFK/MecanumFK`).
- `fn name(&self) -> &str` 가 `&'static str` 으로 강화된 impl 존재 — trait 선언은 `&str` 유지. subtyping 으로 안전. 향후 trait 자체 시그니처 정돈은 TASK-123 §F (navigation-mppi) 에서 검토.
- Phase C 착수 시 `approx` crate 도입 시점 — `probe-tests/adapter_determinism.rs` 에 `float_cmp` 잔여가 남아있어 Phase G 에서 처리 필요.

#### 성공 기준 체크

- [x] `cargo test --workspace` 회귀 0 (1162 유지)
- [x] warning count 이 baseline 대비 200 이상 감소 (537 → 247, -290)
- [x] Policy 위배 변경 0
- [x] 남은 warning 크레이트별 집계표 기록

---

## §C — Clippy Drift Cleanup — Phase C (probe-device + probe-math) (옛 번호 `TASK-123C`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §C |
| 시리즈 | TASK-123 §A–H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123 §A (Policy), TASK-123 §B (auto-fix pass) |
| 세션 | #040 (2026-04-20) |

---

### 의도

`probe-device` (34 warnings, auto-fix 후 잔여 ~5 추정) + `probe-math` (6 warnings, auto-fix 후 잔여 ~3 추정) 에 남은 수동 판단 warning 을 Policy (Appendix C) 기준으로 해결.

#### 이 세션에서 처음 사용될 가능성이 있는 항목

- **`approx = "0.5"` 를 workspace `[dev-dependencies]` 로 추가** — `probe-math` 의 float 수학 테스트에서 첫 사용 예상 (`assert_relative_eq!`).

#### 범위

- probe-device: BMS/Contactor 관련 `cast_*`, `similar_names`, `must_use_candidate` 등
- probe-math: `similar_names` (수학 관용 표기 — `sinr_cosp` vs `siny_cosp` 은 `#[allow]` + 공식 주석), `many_single_char_names` (쿼터니언 `w, x, y, z` — `#[allow]` + 관용 주석), `float_cmp` in tests → `approx` 전환
- 회귀 테스트 (해당 2 크레이트 단위) + workspace 전체 빌드

#### 범위 외

- 다른 크레이트의 warning (Phase D~G)
- `approx` 외 추가 의존성 도입

---

### 성공 기준

- `cargo clippy -p probe-device --all-targets` 0 warnings
- `cargo clippy -p probe-math --all-targets` 0 warnings
- 해당 크레이트 테스트 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재

---

### 참조

- TASK-123 §A (Appendix C Lint Triage Matrix)

---

### 실행 결과 (2026-04-20, 세션 #040)

#### 요약

- `cargo clippy -p probe-device --all-targets` → **0 warnings**
- `cargo clippy -p probe-math --all-targets` → **0 warnings**
- `cargo test --workspace` → **1162 passed / 0 failed / 2 ignored** (baseline 동일, 회귀 0)
- **4 files changed, +63 / -5** (src 파일만)
- 모든 `#[allow]` 에 rationale 주석 부착 (Appendix C.2 2원칙)
- 신규 모듈/크레이트 `#![allow]` 0, 신규 `as` cast 0

#### 변경 내역

| 파일 | lint | 대응 |
|------|------|------|
| `core/probe-device/src/types.rs` | 5x `missing_errors_doc` on `LaserScan2D::validate` / `PointCloud3D::validate` / `DepthImage::validate` / `ScanData::validate` / `ImuData::validate_for_capabilities` | `# Errors` 섹션 추가 (Appendix C.3 "실제 fix 권장") — 각 함수의 실제 error variants 를 doc 에 명시 |
| `core/probe-device/src/sensor.rs:617-622` | 2x `float_cmp` on `MountingPosition::ORIGIN.x/yaw == 0.0` | `#[allow(clippy::float_cmp)]` + RATIONALE — ORIGIN 은 literal `0.0` 을 가진 const 이므로 bit-exact 비교가 의도 (Appendix C.3 bit-exact sentinel) |
| `core/probe-math/src/transform.rs:33-38` | 1x `many_single_char_names` on `Quaternion::new(w, x, y, z)` | `#[allow(clippy::many_single_char_names)]` + RATIONALE — Hamilton 쿼터니언 관례 `w, x, y, z` (Appendix C.3) |
| `core/probe-math/src/transform.rs:76-98` | 2x `similar_names` on `sinr_cosp/siny_cosp`, `cosr_cosp/cosy_cosp` | `#[allow(clippy::similar_names)]` + RATIONALE — ZYX Euler sequence 공식의 표준 중간변수 명명 (Appendix C.3) |
| `core/probe-math/src/odometry.rs:253-263` | 3x `float_cmp` on `vx/vy/omega == 0.0` when `dt == 0` | `#[allow(clippy::float_cmp)]` + RATIONALE — `inverse_odometry_exact` 가 `if dt.abs() < DT_EPSILON { return (0.0, 0.0, 0.0) }` 로 literal sentinel 반환 (Appendix C.3 bit-exact sentinel) |

#### approx 크레이트 도입 연기 결정

TASK-123 §C 계획서는 "`approx = "0.5"` workspace `[dev-dependencies]` 첫 도입 예상" 이라 명시했으나, **실제 triage 결과 probe-device + probe-math 의 float_cmp 5건이 모두 bit-exact sentinel 비교** (ORIGIN const reads, zero-dt short-circuit return) 로 확인되었음.

- Appendix C.3 "Float 비교" 매트릭스: **bit-exact 비교는 `#[allow]` + rationale 로 처리**. 이 경우 `approx` 를 도입하면 오히려 "literal 0.0 값이 변질되면 regression" 이라는 의도를 가릴 수 있음.
- 따라서 이번 Phase 에서는 `approx` 를 workspace `[dev-dependencies]` 에 등록하지 않고, **첫 non-sentinel float 비교가 발견되는 Phase (D~G 중)** 으로 도입을 연기.
- 후속 Phase 에서 `.abs() < TOL` 패턴을 `assert_relative_eq!` / `assert_abs_diff_eq!` 로 교체할 가치가 있다고 판단되는 지점이 나오면, 그 시점에 `Cargo.toml` workspace dependency 를 함께 추가한다 (Appendix C.6 규약).

#### 성공 기준 체크

- [x] `cargo clippy -p probe-device --all-targets` 0 warnings
- [x] `cargo clippy -p probe-math --all-targets` 0 warnings
- [x] 해당 크레이트 테스트 회귀 0 (probe-device 210+ / probe-math 55, workspace 1162 tests 유지)
- [x] 모든 `#[allow]` 에 rationale 주석 존재 (5개소 — `# RATIONALE:` 또는 동치 주석)

#### Phase D~G 입력 잔여 크레이트 (변경 없음)

| Phase | 대상 크레이트 | 잔여 warning (TASK-123 §B 집계) |
|:-----:|--------------|------------------------------:|
| D | probe-robot | 54 |
| E | probe-localization-reflector + probe-perception-traversal-grid | 17 + 25 = 42 |
| F | probe-navigation-hierarchical-mppi + probe-runtime | 40 + 45 = 85 |
| G | probe-tests + adapter/adapter-sim/vda5050/event/filter | 9 + 21 = 30 |
| **합계** | | **211** (auto-fix 후 총 224 − 이번 Phase C 에서 해결한 13) |

#### 인사이트

- **Appendix C.3 "bit-exact sentinel" 규약이 실전에서 유효 검증됨.** 계획서가 "approx 전환" 을 기본값처럼 제시했지만, 실제 코드 triage 시 "literal 반환 sentinel" 이 지배적이면 `#[allow]` 가 올바른 선택. Phase D~G 에서도 각 `float_cmp` 가 production 계산 결과 vs. sentinel 반환 인지 먼저 구분할 것.
- `# Errors` 섹션 작성은 큰 비용이 아니며, 호출자에게 유용한 doc 이므로 `#[allow(clippy::missing_errors_doc)]` 보다 항상 우선 고려.

---

## §D — Clippy Drift Cleanup — Phase D (probe-robot) (옛 번호 `TASK-123D`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §D |
| 시리즈 | TASK-123 §A–H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123 §A (Policy), TASK-123 §B (auto-fix pass), TASK-123 §C (Phase C 인사이트) |
| 세션 | session_2026-04-20_004 (#041) |

---

### 의도

`probe-robot` 의 TASK-123 §B auto-fix 후 잔여 warning 을 수동 트리아지. probe-robot 은 safety / kinematics / motion / health / envelope / mapping / power_envelope / charge_progress 등 모듈이 많고 float 비교 / 수치 cast / 도메인 네이밍이 빈번 → Appendix C 의 `cast_*` SAFETY 주석과 `float_cmp` sentinel/tolerance 분기 패턴이 가장 많이 적용되는 크레이트.

#### 범위

- `core/probe-robot/src/` 전체 (kinematics, motion, safety, snapshot, health, envelope, mapping, power_envelope, charge_progress, smoother, astar, traversal, path_follower, odometry, runtime, motor, types, lib, transform)
- test files 포함 (`#[cfg(test)]` 모듈)
- TASK-103 에서 도입된 새 모듈들의 `cast_*` / `similar_names` 처리

#### 범위 외

- probe-robot 외 크레이트
- probe-robot 의 API 변경 (공개 타입 rename 등)

---

### 성공 기준 (충족 확인)

- ✅ `cargo clippy -p probe-robot --all-targets` 0 warnings
- ✅ `cargo test --workspace` 회귀 0 (1162 passed / 0 failed / 2 ignored, baseline 동일)
- ✅ 모든 `#[allow]` 에 rationale 주석 존재 (Appendix C.2 의 5원칙 준수)
- ✅ SAFETY 주석 형식 일관성 (cast_*) — Appendix C.3 템플릿

---

### 실행 결과 (세션 #041)

#### Baseline Pin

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

#### Triage & 적용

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
| 15 test fns | `float_cmp` × 37 | `#[allow]` + RATIONALE | **전량 bit-exact sentinel** (생성자 pass-through / 대수 통과 / 스텝 함수 / 아키텍처 contract) |

#### 개별 test 함수 (float_cmp)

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

#### approx 크레이트 도입 연기 (두 번째 연기)

Phase C (세션 #040) 와 동일 결과: probe-robot 의 37건 `float_cmp` 전부 bit-exact sentinel 로 판명됨. Appendix C.3 상 `#[allow]` + RATIONALE 이 올바른 선택. `approx` 도입은 **첫 non-sentinel 비교 지점 (Phase E~G 중)** 으로 재연기. 패턴의 견고성 확인 — `knowledge_base.md` 인사이트 #5 가 Phase D 에서도 적용됨.

#### 변경 규모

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

#### 검증

- `cargo clippy -p probe-robot --all-targets` → **0 warnings** ✓
- `cargo test --workspace` → **1162 passed / 0 failed / 2 ignored** (baseline 동일) ✓
- `cargo clippy --workspace --all-targets` 잔여: probe-robot 제거 확인, Phase E/F/G 대상 = localization 17 / perception 25 / navigation 40 / runtime 45 / tests 9 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 (총 157)

---

### 리스크 (회고)

- `probe-robot` 의 workspace 내 소비자 (`probe-runtime`, `probe-tests`, plugins) 영향 없음 — `#[allow]` / 내부 변수 renaming / doc 추가만 수행했고 공개 API 시그니처 변경 없음
- `world_to_grid` 에 `is_finite()` 가드를 추가했으나 기존 `gx < 0.0` 가드로 NaN 은 어차피 통과되고 있었음 — 명시적 가드 추가로 정적 분석 근거 강화, 의미적 회귀 없음 (1162 tests pass 로 확인)

---

### 참조

- TASK-123 §A (Appendix C Lint Triage Matrix)
- TASK-123 §B (auto-fix 후 잔여 warning 집계)
- TASK-123 §C (Phase C 수동 triage 인사이트 — float_cmp bit-exact sentinel 패턴)
- `knowledge_base.md` 인사이트 #5 (float_cmp triage 분기 규약)
- session_2026-04-20_004 (실행 세션 로그)

---

## §E — Clippy Drift Cleanup — Phase E (probe-localization-reflector + probe-perception-traversal-grid) (옛 번호 `TASK-123E`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §E |
| 시리즈 | TASK-123 §A–H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123 §A (Policy), TASK-123 §B (auto-fix pass), TASK-123 §C/D (triage 인사이트) |
| 세션 | session_2026-04-20_006 (#043) |

---

### 의도

plugins 카테고리의 2 크레이트 (localization, perception) 의 남은 pedantic warning 을 Policy 기준으로 해결.

- `plugins/localizations/probe-localization-reflector`
- `plugins/perceptions/probe-perception-traversal-grid`

#### 범위

- 해당 2 크레이트의 lib + tests
- plugins/ 하위의 다른 크레이트는 Phase G 에서 처리

#### 범위 외

- 다른 plugin 카테고리 (navigations → Phase F)
- 알고리즘 변경 (SVD / 인플레이션 커널 구현 변경 등)

---

### 성공 기준 (충족 확인)

- ✅ `cargo clippy -p probe-localization-reflector --all-targets` 0 warnings
- ✅ `cargo clippy -p probe-perception-traversal-grid --all-targets` 0 warnings
- ✅ `cargo test --workspace` 회귀 0 (1162 passed / 0 failed / 2 ignored, baseline 동일)
- ✅ 모든 `#[allow]` 에 rationale 주석 존재 (Appendix C.2 의 5원칙 준수)
- ✅ SAFETY 주석 형식 일관성 (cast_*) — Appendix C.3 템플릿

---

### 실행 결과 (세션 #043)

#### Baseline Pin

`cargo clippy -p probe-localization-reflector -p probe-perception-traversal-grid --all-targets`:

| 크레이트 | lib | test 전용 | 합계 |
|----------|-----|-----------|------|
| probe-perception-traversal-grid | 25 | 0 | 25 |
| probe-localization-reflector | 13 | 5 | 18 |
| **합계** | 38 | 5 | **43** |

(TASK-123 §B 집계 42 = localization 17 기준이었음. 실측 localization 18 로 +1 — 테스트 중복 집계 보정)

#### Lint 분포

**probe-perception-traversal-grid (25)**:

| Lint | 건수 | 위치 |
|------|------|------|
| `cast_possible_wrap` (usize → isize) | 5 | lib.rs (InflationLayer build_kernel/apply) |
| `cast_possible_truncation` (f64 → usize) | 4 | lib.rs compute_window_meta × 3, InflationLayer::new |
| `cast_sign_loss` (f64 → usize) | 4 | 위 4건과 동일 위치 (double lint) |
| `cast_sign_loss` (isize → usize) | 3 | build_kernel 1건 + apply 2건 |
| `cast_precision_loss` (usize → f64) | 2 | center (width/height) |
| `cast_precision_loss` (isize → f64) | 2 | build_kernel (dx/dy) |
| `similar_names` | 2 | polygon_grid_bounds (min_wx/min_wy/max_wx/max_wy 페어) |
| `missing_fields_in_debug` | 1 | `impl Debug for TraversalGrid` (cells 필드 생략) |
| `cast_possible_truncation` (f64 → u8) | 1 | cost_at_distance (decay) |
| `cast_sign_loss` (f64 → u8) | 1 | 위와 동일 위치 |

**probe-localization-reflector (18)**:

| Lint | 건수 | 위치 |
|------|------|------|
| `cast_precision_loss` (usize → f64) | 6 | pose_solver(n), reflector(residuals, n, test), reflector_detector(count, i, test) |
| `similar_names` | 4 | pose_solver (cx_d/cy_d + cx_l/cy_l), reflector_detector (wx_sum/wy_sum), reflector_matcher (d_ik/d_jk) |
| `manual_let_else` | 2 | reflector.rs:97 (scan extract), reflector_matcher.rs:79 (dist_hash.get) |
| `cast_possible_truncation` (usize → u32) | 2 | reflector_detector.rs:40 (hit_count) × lib+test |
| `cast_possible_truncation` (f64 → i64) | 2 | reflector_matcher.rs (55, 74 — distance-hash key) |
| `cast_possible_truncation` (f64 → usize) | 1 | reflector.rs (scan_with_reflectors_at test) |
| `cast_sign_loss` (f64 → usize) | 1 | 위와 동일 위치 |

#### Triage & 적용

| 파일 | lint | 대응 | 이유 |
|------|------|------|------|
| `perception-traversal-grid/lib.rs` Debug impl | `missing_fields_in_debug` | `#[allow]` on impl + RATIONALE | `cells: Vec<u8>` 최대 10^5 bytes, 덤프 시 로그 오염 |
| `perception-traversal-grid/lib.rs` `center` | `cast_precision_loss` (usize→f64) × 2 | fn-level `#[allow]` + SAFETY | grid size ≤ 10^6, f64 mantissa 내 |
| `perception-traversal-grid/lib.rs` `compute_window_meta` | `cast_possible_truncation` + `cast_sign_loss` × 3 | fn-level `#[allow]` + SAFETY | `.ceil()` on 비음수 meter-scale, ≤ 10^5 cells |
| `perception-traversal-grid/lib.rs` `InflationLayer::new` | 2 lints | fn-level `#[allow]` + SAFETY | inflation_radius/resolution 비음수 |
| `perception-traversal-grid/lib.rs` `build_kernel` | `cast_possible_wrap` + `cast_sign_loss` + `cast_precision_loss` | fn-level `#[allow]` + SAFETY | `cell_radius ≤ 10^3`, isize/f64 안전 |
| `perception-traversal-grid/lib.rs` `InflationLayer::apply` | `cast_possible_wrap` + `cast_sign_loss` × 6 | fn-level `#[allow]` + SAFETY | grid 왕복 + 명시적 `gx>=0 && gy>=0` 가드 |
| `perception-traversal-grid/lib.rs` `cost_at_distance` | `cast_possible_truncation` + `cast_sign_loss` | fn-level `#[allow]` + SAFETY | `decay ∈ (0,1]`, 252*decay ∈ (0,252] |
| `perception-traversal-grid/lib.rs` `polygon_grid_bounds` | `similar_names` × 2 | fn-level `#[allow]` + RATIONALE | AABB 관례 (`w` = world prefix) |
| `localization-reflector/pose_solver.rs` `solve_pose` | `similar_names` × 2 + `cast_precision_loss` | fn-level `#[allow]` + RATIONALE | 2D Procrustes 중심점 관례 (`_d`/`_l` suffix) |
| `localization-reflector/reflector.rs` scan extract | `manual_let_else` | **실제 fix** (let-else 변환) | semantic 등가, 표현 개선 |
| `localization-reflector/reflector.rs` rms 계산 | `cast_precision_loss` | line-level `#[allow]` + SAFETY | residual count ≡ matches.len() < 100 |
| `localization-reflector/reflector.rs` `scan_with_reflectors_at` test | 3 lints | fn-level `#[allow]` + SAFETY | test fixture, n=360 constant |
| `localization-reflector/reflector_detector.rs` `detect_reflectors` | `cast_possible_truncation` | fn-level `#[allow]` + SAFETY | hit_count (group size) < 10^4 |
| `localization-reflector/reflector_detector.rs` `compute_center` | `similar_names` + `cast_precision_loss` × 2 | fn-level `#[allow]` + RATIONALE | weighted sum 관례 (`wx_sum`/`wy_sum`) |
| `localization-reflector/reflector_detector.rs` `make_scan` test | `cast_precision_loss` | fn-level `#[allow]` + SAFETY | test fixture, small constant n |
| `localization-reflector/reflector_matcher.rs` `match_by_triangle` | `similar_names` + `cast_possible_truncation` × 2 | fn-level `#[allow]` + RATIONALE | 삼각 거리 관례 (`d_ik`/`d_jk`) + 거리 해시 key |
| `localization-reflector/reflector_matcher.rs` dist_hash lookup | `manual_let_else` | **실제 fix** (let-else 변환) | semantic 등가 |

#### 실제 fix 항목 (#[allow] 미사용)

- `reflector.rs:97` — `if let Some(ScanData::Scan2D(s)) = &input.scan { s } else { ...; return; };` → `let Some(ScanData::Scan2D(scan)) = &input.scan else { ...; return; };` (let-else 패턴)
- `reflector_matcher.rs:79` — `match dist_hash.get(&key) { Some(v) => v, None => continue, };` → `let Some(candidates) = dist_hash.get(&key) else { continue };`

두 건 모두 TASK-123 §B auto-fix 에서 semantic-touching 으로 간주되어 제외되었으나, Phase B 의 mppi.rs 선례 (동일 패턴 수동 변환 + 회귀 0 검증) 와 동일 구조로 안전하게 적용 가능.

#### approx 크레이트 도입 3차 연기

Phase E 에는 **`float_cmp` 가 0건**. Phase C/D 의 "bit-exact sentinel vs. tolerance" 분기 판단 자체가 필요 없음. Appendix C.3 상 `approx` 도입은 Phase F/G 로 재이월.

(Phase C·D·E 세 차례 연기 → 패턴 상 production 코드는 sentinel 반환 위주, tolerance-필요 비교는 거의 test 코드에 존재. `approx` 필요성은 Phase F (navigation) 또는 Phase G (tests + 소형 크레이트) 에서 재평가.)

#### 변경 규모

`git diff --stat -- plugins/`:

```
plugins/localizations/probe-localization-reflector/src/pose_solver.rs      |  ~11 +
plugins/localizations/probe-localization-reflector/src/reflector.rs        |  ~15 +/-
plugins/localizations/probe-localization-reflector/src/reflector_detector.rs | ~20 +
plugins/localizations/probe-localization-reflector/src/reflector_matcher.rs |  ~15 +/-
plugins/perceptions/probe-perception-traversal-grid/src/lib.rs              |  ~50 +
```

(최종 커밋 시 `git diff --stat` 로 확정)

#### 검증

- `cargo clippy -p probe-perception-traversal-grid --all-targets` → **0 warnings** ✓
- `cargo clippy -p probe-localization-reflector --all-targets` → **0 warnings** ✓
- `cargo test -p probe-perception-traversal-grid` → 26/0 passed ✓
- `cargo test -p probe-localization-reflector` → 23/0 passed ✓
- `cargo test --workspace` → **1162 passed / 0 failed / 2 ignored** (baseline 동일) ✓
- `cargo clippy --workspace --all-targets` 잔여: perception + localization 0 확인, Phase F/G 대상 = navigation 40 / runtime 45 / tests 9 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 = **114 warnings** (이전 157 대비 -43)

---

### 관측 (Phase E 특이점)

1. **`float_cmp` 0건** — Phase C/D 의 주력 lint 가 Phase E 에는 등장하지 않음. 반사판 알고리즘은 `.abs() < TOL` 패턴으로 이미 표현되어 있어 clippy 가 `float_cmp` 를 트리거하지 않음 (production 코드). test 에서도 `.abs() < TOL` 사용.
2. **`manual_let_else` 실제 fix 적용** — semantic-touching 이라 TASK-123 §B auto-fix 에서 제외되었으나, Phase B 의 mppi.rs 선례와 동일 안전성. 2건 모두 변환 (표현 개선, 코드 품질 향상).
3. **`missing_fields_in_debug`** — Phase E 에 신규 등장. `TraversalGrid::cells: Vec<u8>` (최대 10^5 bytes) 의 의도적 생략. impl-level `#[allow]` 로 처리. `finish_non_exhaustive()` 대안도 고려되었으나 diagnostic UX 변화 최소화를 위해 `.finish()` 유지.
4. **`cast_possible_wrap`** — Phase D 미등장 lint. grid 좌표 `usize ↔ isize` 왕복에 집중 발생. Appendix C.3 SAFETY 패턴 자연 확장 (grid size ≤ 10^5 cells bound).
5. **`similar_names` 도메인 확장** — Phase C 의 Euler `sinr_cosp/siny_cosp` 패턴과 동일 논리 확장: AABB 관례 (`min_wx/max_wx`), Procrustes 중심점 (`cx_d/cx_l`), weighted sum (`wx_sum/wy_sum`), 삼각 거리 (`d_ik/d_jk`). 전부 fn-level `#[allow]` + RATIONALE.

---

### 리스크 (회고)

- 2건의 실제 fix (`manual_let_else` 변환) 는 semantic 등가 검증을 `cargo test` 회귀 0 으로 확인. Phase B 의 mppi.rs 선례와 동일 패턴이라 재검증 코스트 최소.
- `missing_fields_in_debug` 처리에서 Debug output 포맷은 무변경 (필드 추가 X). 이 Debug 에 의존하는 로그 파서가 있다면 영향 없음.
- `InflationLayer::apply` 의 fn-level `#[allow(cast_possible_wrap, cast_sign_loss)]` 는 함수 내 6건을 일괄 커버. 향후 apply 에 새로운 cast 가 추가될 경우 SAFETY 주석 갱신 필요.

---

### 참조

- TASK-123 §A (Appendix C Lint Triage Matrix)
- TASK-123 §B (auto-fix 후 잔여 집계)
- TASK-123 §C (Phase C 인사이트 — `float_cmp` bit-exact sentinel 패턴)
- TASK-123 §D (Phase D 확장 — 5 sentinel 패턴 + quadsteer FK `similar_names`)
- `knowledge_base.md` 인사이트 #5 (float_cmp triage)
- session_2026-04-20_006 (실행 세션 로그)

---

## §F — Clippy Drift Cleanup — Phase F (probe-navigation-hierarchical-mppi + probe-runtime) (옛 번호 `TASK-123F`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §F |
| 시리즈 | TASK-123 §A–H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123 §A (Policy), TASK-123 §B (auto-fix pass) |
| 세션 | #044 (2026-04-20) |

---

### 의도

2번째 큰 크레이트 쌍 정리.

- `plugins/navigations/probe-navigation-hierarchical-mppi` (실측 34 warnings — lib 33 + test extras)
- `core/probe-runtime` (실측 45 warnings — lib 43 + test extras)

#### 범위

- 해당 2 크레이트의 lib + tests

#### 범위 외

- MPPI 알고리즘 변경, runtime 스레드 구조 변경

---

### 성공 기준

- `cargo clippy -p probe-navigation-hierarchical-mppi --all-targets` 0 warnings ✅
- `cargo clippy -p probe-runtime --all-targets` 0 warnings ✅
- 테스트 회귀 0 — 1162 passed / 0 failed / 2 ignored ✅
- 모든 `#[allow]` 에 RATIONALE/SAFETY 주석 존재 ✅

---

### 실행 결과

#### 범위 & baseline

| 크레이트 | baseline | post | 처리 |
|----------|----------|------|------|
| probe-navigation-hierarchical-mppi | 34 | 0 | astar.rs / mppi.rs / node_link.rs / smoother.rs |
| probe-runtime | 45 | 0 | async_bridge.rs / control_thread.rs / process.rs / safety_thread.rs / thread.rs |
| **합계** | **79** | **0** | **9 files +162/-19** |

Workspace 잔여: **114 → 30** (= tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1 → TASK-123 §G 범위).

#### Triage 표 (Appendix C.3 적용)

##### probe-navigation-hierarchical-mppi (34 → 0)

| Lint | 건수 | 패턴 | 적용 |
|------|------|------|------|
| `cast_*` (possible_truncation / possible_wrap / sign_loss / precision_loss) | 17 | A* 좌표 wrap (usize↔i32 bounds guard) + usize→u8 direction idx (NEIGHBORS 8개) + `usize as f64` cost normalization (`traj.len()-1` ≤ time_steps ~100) + `.ceil() as usize` arc steps (bounded) | fn-level `#[allow]` + SAFETY/RATIONALE |
| `similar_names` | 3 | A* `search` (sx/sy/gx/gy/nx/ny 좌표), `planned_path_feeds_into_waypoint_planner` test (planner/planned), `astar_output_to_smooth_to_planner` test (planner/smoother/planned/smoothed) | fn-level `#[allow]` + RATIONALE |
| `float_cmp` | 4 | same-cell short-circuit 반환값 (`0.0` sentinel), MPPI determinism test (bit-exact 같은 시드), GoalCost 먼-거리 early-return sentinel | fn-level `#[allow]` + RATIONALE |
| `manual_let_else` | 4 | node_link.rs 3건 + mppi.rs 1건 — `match Option { Some => .., None => return }` 패턴 | **실제 fix (let-else 변환)** |

##### probe-runtime (45 → 0)

| Lint | 건수 | 패턴 | 적용 |
|------|------|------|------|
| `needless_pass_by_value` | 20 | thread body fn (spawn / control_loop / localization_loop / navigation_loop / perception_loop / safety_loop) — 모든 by-value arg 는 thread closure 로 move 되는 소유 자원 (channel endpoint, Arc, ShutdownSignal, Heartbeat, SharedState) | fn-level `#[allow]` + RATIONALE |
| `cast_possible_truncation` | 4 | `Duration::as_millis() as u64` × 3 (epoch elapsed, ~584M-year overflow) + `control_loop` clamped delta_ms (config.interval_ms\*2 ≤ u32) | fn-level `#[allow]` + SAFETY |
| `missing_panics_doc` | 11 | Mutex poisoning panics (SafetyInputs battery/contactor × 4, SharedHealthState envelope/demand × 4), thread spawn `.expect` (SafetyThreadHandle::spawn + RobotProcess::spawn), TickTimer::from_ms assert | **# Panics 섹션 추가** |
| `missing_errors_doc` | 4 | ControlThreadHandle::join + SafetyThreadHandle::join + RobotProcess::send_command + RobotProcess::shutdown | **# Errors 섹션 추가** |
| `used_underscore_binding` | 2 | async_bridge.rs test `_sync_cmd_tx` 가 실제 spawn arg 로 사용됨 | **rename (`_sync_cmd_tx` → `sync_cmd_tx`)** |

#### Phase F 특이점

1. **실제 fix 4건 (manual_let_else)** — node_link.rs `compute_transition` 에서 3개 연속 match→let-else, mppi.rs `MppiNavigator::update` goal 언래핑. TASK-123 §B auto-fix 에서 semantic-touching 변환은 이미 적용되었으나 `return with side effects` (추가 statement 포함) 케이스는 수동 변환 필요.
2. **실제 fix 2건 (used_underscore_binding)** — async_bridge.rs 테스트에서 `_sync_cmd_tx` 바인딩은 스폰 arg 로 실제 사용됨. 관례상 underscore prefix 는 "의도적 미사용" 인데 여기선 일관성 위배. rename 이 표준 답.
3. **`approx` 크레이트 4차 연기** — Phase F 의 `float_cmp` 4건 전부 bit-exact sentinel (same-cell `0.0`, determinism bit-exact seed match, early-return `0.0`) 로 판명. knowledge_base 인사이트 #5 의 4번째 분기 추가 기록. 실제로 이제 시리즈 전체 (C+D+E+F = 47건) 에서 `approx` 도입 후보는 0건. Phase G (tests + 작은 크레이트) 가 마지막 기회.
4. **`needless_pass_by_value` 20건 일괄 처리** — `thread::spawn` 을 쓰는 모든 worker 함수가 패턴 대상. 코멘트는 fn 마다 1~2줄로 공통 RATIONALE ("thread body — owns X for its lifetime") 유지.
5. **# Panics/# Errors 섹션 15건 추가** — doc quality 개선 (실질적인 산출물). 특히 mutex poisoning panic 은 safety subsystem 의 fail-fast 시그널로 명시.

#### 검증

```bash
cargo clippy -p probe-navigation-hierarchical-mppi --all-targets --no-deps  # 0 warnings
cargo clippy -p probe-runtime --all-targets --no-deps                        # 0 warnings
cargo clippy --workspace --all-targets                                        # 잔여 30 (TASK-123 §G 범위)
cargo test --workspace                                                        # 1162 passed / 0 failed / 2 ignored
```

---

### 리스크 (회고)

- **(해소됨)** MPPI `similar_names` 예상치 → 실제는 `search` fn 하나로 수렴 (이미 `#[allow]` 있던 지점). 통합 테스트 쪽 2건만 추가. 모듈 레벨 `#![allow]` 유혹은 현실화되지 않음.
- **(해소됨)** runtime `format_args inline` → 이번 Phase 에서 발견되지 않음 (Phase B auto-fix 에서 이미 처리).
- **(새로 발견)** `needless_pass_by_value` 가 thread body 패턴에 대량 집중 — fn-level `#[allow]` 반복이 되었으나 Policy 에 따라 최소 단위 유지 (모듈 레벨 silence 회피).

---

### 참조

- TASK-123 §A (Appendix C)
- 세션 #044 (2026-04-20) 세션 로그
- knowledge_base 인사이트 #5 — float_cmp bit-exact vs. tolerance (4차 validation)

---

## §G — Clippy Drift Cleanup — Phase G (probe-tests + 나머지 작은 크레이트) (옛 번호 `TASK-123G`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §G |
| 시리즈 | TASK-123 §A–H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** (2026-04-22 #045) |
| 의존 | TASK-123 §A (Policy), TASK-123 §B (auto-fix pass) |
| 세션 | #045 (2026-04-22) |

---

### 의도

남은 작은 크레이트들의 warning 을 일괄 정리하여 workspace 0 warnings 에 도달.

#### 대상 크레이트 (실측 30건)

- `probe-tests` (9 warnings, test-only)
- `probe-adapter-vda5050` (8, test)
- `probe-adapter` (5, test)
- `probe-adapter-sim` (5, test)
- `probe-event` (2, test)
- `probe-filter` (1, test)

#### 범위

- 해당 크레이트들의 lib + tests
- 각 크레이트 cargo clippy 0 warnings 확인

#### 범위 외

- workspace 전체 재검증 (TASK-123 §H)

---

### 성공 기준

- 위 크레이트들 개별로 `cargo clippy -p <crate> --all-targets` 0 warnings → **달성**
- 테스트 회귀 0 → **달성** (1162 passed)
- 모든 `#[allow]` 에 rationale 주석 존재 → **달성** (SAFETY/RATIONALE 필수)

---

### 실행 결과 (2026-04-22 #045)

#### Baseline (실측)

| 크레이트 | warnings | 주요 lint |
|----------|---------|-----------|
| probe-tests | 9 | float_cmp |
| probe-adapter-vda5050 | 8 | float_cmp |
| probe-adapter | 5 | float_cmp |
| probe-adapter-sim | 5 | float_cmp |
| probe-event | 2 | too_many_lines |
| probe-filter | 1 | cast_precision_loss |
| **합계** | **30** | float_cmp 27 + too_many_lines 2 + cast_precision_loss 1 |

#### Post

- 각 크레이트 개별 `cargo clippy -p <crate> --all-targets`: **0 warnings** ✓
- `cargo clippy --workspace --all-targets`: **0 warnings** ✓
- `cargo test --workspace`: **1162 passed / 0 failed / 2 ignored** (baseline 동일)

#### Triage 표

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

#### Approx 크레이트 5차 연기 (최종)

Phase G 의 `float_cmp` 27건 전부 bit-exact sentinel (3 패턴 — literal pass-through / paused snapshot / determinism 비교) 로 판명.

**시리즈 누적 (C+D+E+F+G = 74건 float_cmp) 중 approx 후보 0건.**

특히 `adapter_determinism.rs` 의 `sim_adapter_position_determinism` 은 **determinism test** 로, tolerance 비교를 사용하면 determinism 회귀를 감출 수 있으므로 strict equality 가 의도된 invariant 임. Approx 도입 부적절.

**결론**: `approx` 크레이트 도입은 TASK-123 §H 이후 실제 계산 코드 (production path) 에서 tolerance 비교가 처음 등장할 때로 최종 이월. 현재까지의 전 코드베이스에서 `float_cmp` 는 전부 의도된 bit-exact sentinel 이며, `#[allow]` + RATIONALE 이 올바른 조치임.

#### 변경 파일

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

### 참조

- TASK-123 §A (Appendix C — Clippy Policy)
- TASK-123 §B (auto-fix 후 잔여 집계)
- TASK-123 §C (device + math) — float_cmp 5건 sentinel
- TASK-123 §D (robot) — float_cmp 37건 sentinel
- TASK-123 §E (localization + perception) — float_cmp 0건
- TASK-123 §F (navigation + runtime) — float_cmp 4건 sentinel
- **knowledge_base.md 인사이트 #5 5번째 분기** — approx 5차 연기 (최종 결정 지점)
- **다음**: TASK-123 §H (최종 검증 + CI `-D warnings` gate 수립)

---

## §H — Clippy Drift Cleanup — Phase H (Final Verification + CI Gate Strengthening) (옛 번호 `TASK-123H`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123 §H |
| 시리즈 | TASK-123 §A–H (**최종**) |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge + Sage (검증) |
| 상태 | **Done** (2026-04-22 #045) |
| 의존 | TASK-123 §A–G (전부 완료) |
| 세션 | #045 (2026-04-22, TASK-123 §G 연장 세션) |

---

### 의도

전체 정리 완료 후 **workspace 전체 0 warnings 기준선 확정** + **CI 에서 `-D warnings` 로 regression 방지 gate 수립** + **전체 `#[allow]` 감사**.

#### 범위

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

#### 범위 외

- 의존성 업그레이드
- 전체 rustc 버전 업그레이드

---

### 성공 기준

- [x] 최종 검증 4항목 전부 pass — 달성
- [x] CI `-D warnings` 실상 확인 (3-OS matrix) — 달성
- [x] Over-allow audit 완료 + 실제 조치 완료 — 달성 (14 findings → 14 remediations)
- [x] Appendix C.8 Verified pin — 달성

---

### 실행 결과 (2026-04-22 #045)

#### Sub-step H1 — Over-allow Audit Remediation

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

**commit**: `55fa969` refactor(clippy-1.94): TASK-123 §H Sub-step H1 — over-allow audit remediation, 9 files +38/-1.

#### Sub-step H2 — CI Gate Verification + Proto Exception

- **CI gate 실상**: `.github/workflows/ci.yml:52` 에 이미 `cargo clippy --workspace --all-targets -- -D warnings` 존재. 기존 pedantic warning 537건 상태에서 CI 가 통과했던 원인 → 이번 Phase G 완료로 실제 regression-gate 로 작동 시작.
- **Proto 예외 명시화**: `proto/probe-proto/Cargo.toml` 에 "workspace lints 미적용 — tonic-build auto-generated" NOTE 주석 추가. Appendix C.9 에 공식 예외 문서화. 시도: `[lints] workspace = true` 적용 시 pedantic 117 warnings 발생 → 원복 + 명시화.
- **최종 검증 (commit `55fa969` 시점)**:
  - `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings, 0 errors** ✓
  - `cargo test --workspace`: **1162 passed / 0 failed / 2 ignored** ✓
  - `cargo fmt --all -- --check`: **clean** ✓
  - `cargo build --workspace --release`: **clean** ✓

#### 변경 파일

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

#### 시리즈 종결 요약

- **workspace 누적 537 → 0 warnings** (TASK-123 §A–H)
- **100건 fn-level `#[allow(clippy::...)]` 전부 SAFETY 또는 RATIONALE 주석 존재**
- **Module-level `#![allow]` 0건** (Appendix C 정책 — 최소 scope 유지)
- **approx 크레이트 미도입 (최종)** — 시리즈 누적 74건 float_cmp 전부 bit-exact sentinel
- **CI regression gate** — `-D warnings` 3-OS matrix 강제 (Ubuntu / Windows / macOS)
- **Proto 예외** — 단 하나의 workspace 예외 (auto-generated)

---

### 이 시리즈에서 축적된 지식 (knowledge_base 참조)

- 인사이트 #5 — `float_cmp` triage 3 sub-pattern: (i) literal pass-through, (ii) paused-state snapshot, (iii) determinism. 향후 clippy drift 시 즉시 참조 기준
- Appendix C — Clippy Policy & `#[allow]` Convention (C.1~C.9)
- `cast_*` SAFETY 주석 양식: "bound by X (typically ≤ Y); `f64` mantissa (2^52) loses no precision"

---

### 참조

- TASK-123 §A–G 세션 로그 #038~045
- `.github/workflows/ci.yml:52` CI gate
- `coding_convention.md` Appendix C.8~C.9
- knowledge_base 인사이트 #5
