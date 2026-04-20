# TASK-123B: Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123B |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | **TASK-123A** (Policy 확정) |
| 세션 | #039 (2026-04-20) |
| 커밋 | `c3b3a42` (refactor) + docs sync commit (세션 #039) |

---

## 의도

`cargo clippy --fix --workspace --allow-dirty --all-targets` 를 안전하게 일괄 실행하여 auto-fix 가능한 ~250건의 pedantic warning 을 선행 처리. Phase C~G 에서는 수동 판단 필요한 warning 만 남겨 리뷰 집중도를 높임.

### 범위

- workspace 전체 auto-fix 실행 (실험적 보수/회귀 방지 포함)
- 회귀 검증: `cargo test --workspace` (1162 tests 유지)
- `cargo clippy --workspace --all-targets 2>&1` 재집계 → 크레이트별 남은 warning 수 기록
- TASK-123A 의 Appendix C 와 대조하여, auto-fix 결과가 policy 에 위배되는 항목이 있으면 rollback 후 별도 세션에서 수동 처리 (예: `doc_markdown` 은 auto-fix 로도 안전하지만, `manual_let_else` 같은 구조 변경은 신중)
- Commit 2건 분리: (1) `refactor(clippy-1.94): workspace auto-fix pass` + (2) `docs(cowork): TASK-123B complete — N warnings → M`

### 범위 외

- `#[allow]` 추가 (Phase C~G)
- 수동 리팩터링 (Phase C~G)
- CI 설정 변경 (Phase H)

---

## 실행 프로세스 (체크리스트)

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

## 성공 기준

- `cargo test --workspace` 회귀 0 (1162 tests 유지)
- `cargo clippy --workspace --all-targets` warning count 이 baseline 대비 최소 200 이상 감소
- Policy 위배 변경 0 (또는 rollback 완료)
- 남은 warning 크레이트별 집계표 세션 로그 / my_state 에 기록

---

## 리스크

- auto-fix 가 semantic 변경을 일으킬 가능성 — `manual_let_else`, `single_match_else` 등은 의도적으로 보수적으로 처리 필요. `--fix` 가 변환한 결과가 원본과 등가인지 git diff 로 반드시 개별 확인.
- `doc_markdown` 의 백틱 추가가 doc 내부에 의도한 plain text (예: 사람 이름, URL) 를 망가뜨릴 수 있음 — diff 확인.

---

## 참조

- TASK-123A: Policy & Convention (Appendix C)
- `coding_convention.md` Appendix C (Lint Triage Matrix)

---

## 실행 결과 (2026-04-20, 세션 #039)

### 요약

- `cargo clippy --fix --workspace --allow-dirty --all-targets` 일괄 적용 + `cargo fmt --all`
- **39 files changed, +374 / -384** (commit `c3b3a42`)
- 회귀 테스트: **1162 passed / 0 failed / 2 ignored** (baseline 동일)
- Warning count: **537 → 247 (-290, -54%)** — 성공기준 ≥200 감소 충족
- `#[allow]` 신규 추가 0, `#![allow]` 신규 추가 0, 신규 `as` cast 0 — **Appendix C.2 5원칙 무위배**
- Baseline 실측치가 TASK-123A 추정 ~400 보다 137건 많음 (537). 대부분이 단일 크레이트 (`probe-robot` 169 / `probe-navigation-hierarchical-mppi` 103 / `probe-runtime` 82) 에 집중됨이 확인

### 변경 lint 카테고리 (Appendix C.3 "실제 fix" 분류)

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

### 크레이트별 잔여 warning (Phase C~G 입력)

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

### 리스크 / 특이사항

- `match X { A => .., _ => debug_assert!(false); ZERO }` 형태 다수 fall-back 이 `if let A = X { .. } else { .. }` 로 변환됨. semantic 등가 + 테스트 통과 확인 (kinematics.rs `DifferentialFK/SingleSteerFK/DoubleSteerFK/MecanumFK`).
- `fn name(&self) -> &str` 가 `&'static str` 으로 강화된 impl 존재 — trait 선언은 `&str` 유지. subtyping 으로 안전. 향후 trait 자체 시그니처 정돈은 TASK-123F (navigation-mppi) 에서 검토.
- Phase C 착수 시 `approx` crate 도입 시점 — `probe-tests/adapter_determinism.rs` 에 `float_cmp` 잔여가 남아있어 Phase G 에서 처리 필요.

### 성공 기준 체크

- [x] `cargo test --workspace` 회귀 0 (1162 유지)
- [x] warning count 이 baseline 대비 200 이상 감소 (537 → 247, -290)
- [x] Policy 위배 변경 0
- [x] 남은 warning 크레이트별 집계표 기록
