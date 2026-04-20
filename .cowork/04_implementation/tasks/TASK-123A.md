# TASK-123A: Clippy Drift Cleanup — Phase A (Policy & Convention)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123A |
| 시리즈 | **TASK-123A ~ TASK-123H** (Workspace Pedantic Drift 전량 정리, clippy 1.94.1) |
| 관련 Milestone | MS-004 (Infra/Quality) — 활성 milestone 귀속, 실제 영향 범위는 workspace 전체 |
| 관련 Intent | 전 Intent (workspace 품질 기준선) |
| 담당 | Forge |
| 상태 | In Progress (2026-04-20 #038) |
| 의존 | 없음 (Phase A 는 policy 작성 only) |
| 시작일 | 2026-04-20 |
| 세션 | #038 |

---

## 의도

Workspace 전역에 누적된 **약 400건의 pedantic warnings** (14 크레이트, `clippy::pedantic = "warn"` 설정 이래 TASK-001 부터 누적) 를 정식으로 정리하기 위한 시리즈의 **첫 단계 — Policy & Convention 확정**.

- Phase A 의 역할은 **일관된 판단 근거 문서화** — 크레이트별 세션 (Phase C~G) 에서 `#[allow]` 판단이 드리프트하지 않도록 선행 고정.
- 실제 코드 수정은 Phase B 부터.

### 범위 (Phase A)

1. `coding_convention.md` 에 **Appendix C (Clippy Policy & Allow Convention + Lint Triage Matrix)** 작성
2. TASK-123 시리즈 (A~H) registry 등록 + MS-004 milestone 반영
3. Phase B~H 각각의 scope/의존/성공기준 초안

### 범위 외 (Phase A 에서 하지 않음)

- 실제 코드 수정 (Phase B~G)
- `approx` crate 실제 dev-dep 추가 (Phase C 에서 첫 사용시 동시 도입)
- CI 의 `-D warnings` 강화 (Phase H — 모든 warning 0 된 후에 최종 gate 로서 도입)

---

## 본질 결정 (시리즈 공통, Human 승인 세션 #038)

### Scope

- **A. 전량 정리** (전체 ~400 pedantic warnings, tests 포함).
- 비판적 검토 시점에 B/C/D 대안 존재했으나 Human 은 "품질 기준선을 제대로 세우는" 방향 (A) 선택.

### Q1 — 세션 분할 전략: Hybrid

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

### Q2 — ADR 등록 여부: 불필요

- 이 결정은 **task 실행 전략** 이지 architecture 결정이 아님.
- 단, 재사용 가능한 규약은 `coding_convention.md` Appendix C 로 승격 → 향후 다른 clippy drift 이벤트 (예: 1.95, 1.96) 에서도 참조.

### Q3 — `#[allow]` 선언 위치: 최소 단위

- 함수 / 변수 / expression attribute 수준 (`#[allow(clippy::cast_possible_truncation)]` 을 해당 statement 위에).
- 모듈 단위 `#![allow]` 는 **명시적으로 그 모듈 전체가 해당 lint 의 성격과 맞을 때만** (예: FFI 바인딩 모듈의 `cast_sign_loss`).
- 크레이트 단위 `#![allow]` 는 금지 (기본적으로 prohibition level).

### Q4 — `#[allow]` rationale 주석: 필수

- 모든 `#[allow(...)]` 에 **한 줄 이상 주석** (직전 줄 또는 attribute 우측 inline):
  ```rust
  // SAFETY: grid index bounded by width*height (<= usize::MAX/4), truncation impossible
  #[allow(clippy::cast_possible_truncation)]
  let idx = (y * width + x) as usize;
  ```
- future reader 가 "이 allow 가 의도적인지 실수인지" 알 수 있게.
- Reviewer 는 rationale 누락 시 PR reject.

### Q5 — `float_cmp` in tests: `approx` crate 도입

- **Production 코드**: `(a - b).abs() < EPS` (inline epsilon) + 필요시 `ApproxEq` 도메인 함수 정의.
- **Test 코드**: `approx::assert_relative_eq!` / `assert_abs_diff_eq!` 사용.
- `approx = "0.5"` 는 workspace `[dev-dependencies]` 로 등록 (Phase C 의 첫 사용 시점에 실제 추가).
- `#[allow(clippy::float_cmp)]` 은 **"의도적 bit-exact 비교" 만** (예: enum discriminant 로 사용되는 float 상수, 0.0 / 1.0 확정값).

### Q6 — `cast_*` in domain code: `#[allow]` + SAFETY 스타일 주석

- 대상: `cast_possible_truncation` / `cast_sign_loss` / `cast_precision_loss` / `cast_lossless` / `cast_possible_wrap`
- 시뮬레이션 domain 특성 상 `f64 → i32 / usize` (grid index, timestamp), `i64 → u64` (monotonic counter) 등이 **의도적**.
- `.try_into()` + `.expect()` 는 hot path 에 분기 오버헤드 + panic 경로 추가 → 오히려 손해 (시뮬 성능 요건).
- 대안: `// SAFETY: <경계조건>` 형식 주석 + `#[allow]`.
- 단, **경계조건이 증명되지 않은 cast** 는 `#[allow]` 금지 → 실제 bound check 또는 `.try_into()` 로 해결.

### Q7 — Tests 포함 여부: 포함

- `cargo clippy --all-targets` 기준 0 warnings.
- "workspace clippy 0 warnings" 를 신뢰할 수 있는 재진입 기준선으로 삼으려면 tests 도 clean 해야 함.
- test 전용 허용 패턴은 Appendix C 에 정리 (예: `assert_eq!` 의 `float_cmp` 는 `assert_relative_eq!` 로 일괄 전환).

---

## 산출물 (Phase A)

| # | 산출물 | 파일 | 상태 |
|---|--------|------|------|
| 1 | Appendix C 섹션 (Clippy Policy + Allow Convention + Lint Triage Matrix) | `.cowork/04_implementation/coding_convention.md` | 작성 |
| 2 | TASK-123A.md (이 문서) | `.cowork/04_implementation/tasks/TASK-123A.md` | 작성 |
| 3 | TASK-123B~H.md stub | `.cowork/04_implementation/tasks/TASK-123{B..H}.md` | 작성 |
| 4 | task_registry.md Infra/Quality 서브섹션 + 8 rows | `.cowork/04_implementation/task_registry.md` | 갱신 |
| 5 | MS-004 milestone 에 Infra/Quality 섹션 추가 | `.cowork/04_implementation/milestones/MS-004_Robot_Control_Enrichment.md` | 갱신 |

---

## 성공 기준 (Phase A)

- Appendix C 가 coding_convention.md 에 반영됨
- TASK-123B~H 가 registry 에 올라가 다음 세션에서 즉시 착수 가능
- Phase B 가 참조할 "auto-fix 실행 프로세스 + 회귀 검증 체크리스트" 가 TASK-123B.md 에 요약됨

---

## 다음 단계

- **Phase B (TASK-123B)**: Workspace auto-fix pass (`cargo clippy --fix --workspace --allow-dirty --all-targets`), 회귀 테스트 (1162 tests 유지), 남은 warning 재집계
- Phase C 부터는 Appendix C 기준으로 수동 판단
